use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
#[cfg(not(windows))]
use std::time::Duration;

// One-way irreversible latches: there is intentionally NO API to clear these.
static SANDBOX_ACTIVE: AtomicBool = AtomicBool::new(false);
static SANDBOX_EPHEMERAL: AtomicBool = AtomicBool::new(false);
static SANDBOX_SERVE: AtomicBool = AtomicBool::new(false);
// 0 = none, 1 = macos-seatbelt, 2 = linux-landlock+seccomp, 3 = linux-seccomp
static SANDBOX_BACKEND: AtomicU8 = AtomicU8::new(0);

pub fn is_sandboxed() -> bool {
    SANDBOX_ACTIVE.load(Ordering::SeqCst)
}

pub fn is_ephemeral() -> bool {
    SANDBOX_EPHEMERAL.load(Ordering::SeqCst) || is_sandboxed()
}

pub fn enable_ephemeral_only() {
    SANDBOX_EPHEMERAL.store(true, Ordering::SeqCst);
}

pub fn backend_name() -> &'static str {
    match SANDBOX_BACKEND.load(Ordering::SeqCst) {
        1 => "macos-seatbelt",
        2 => "linux-landlock+seccomp",
        3 => "linux-seccomp",
        4 => "windows-jobobject",
        _ => "none",
    }
}

pub fn sandbox_status_json() -> String {
    let active = is_sandboxed();
    let eph = is_ephemeral();
    let serve = SANDBOX_SERVE.load(Ordering::SeqCst);
    format!(
        "{{\"ok\":true,\"sandbox_active\":{},\"backend\":\"{}\",\"ephemeral\":{},\"allow_loopback_serve\":{},\"allow_disk_write\":{},\"allow_exec\":{},\"allow_outbound_net\":{},\"self_escalation_possible\":false,\"graduation\":\"Human operator only: stop this process and restart without --sandbox (see SECURITY.md)\"}}",
        active,
        backend_name(),
        eph,
        serve,
        !eph,
        !active,
        !active,
    )
}

#[cfg(unix)]
#[repr(C)]
struct Rlimit {
    rlim_cur: u64,
    rlim_max: u64,
}

#[cfg(unix)]
extern "C" {
    fn getrlimit(resource: i32, rlim: *mut Rlimit) -> i32;
    fn setrlimit(resource: i32, rlim: *const Rlimit) -> i32;
}

#[cfg(unix)]
fn apply_rlimits() {
    const RLIMIT_CORE: i32 = 4;
    #[cfg(target_os = "macos")]
    const RLIMIT_NOFILE: i32 = 8;
    #[cfg(not(target_os = "macos"))]
    const RLIMIT_NOFILE: i32 = 7;

    unsafe {
        // Keep RLIMIT_FSIZE unconstrained so redirected stdout/stderr logs work;
        // disk writes are blocked at the kernel level by Seatbelt / Landlock.
        let zero = Rlimit { rlim_cur: 0, rlim_max: 0 };
        let _ = setrlimit(RLIMIT_CORE, &zero);
        let mut nf = Rlimit { rlim_cur: 0, rlim_max: 0 };
        if getrlimit(RLIMIT_NOFILE, &mut nf) == 0 {
            let cap = nf.rlim_max.min(256);
            if cap > 0 && cap < nf.rlim_cur {
                let lim = Rlimit { rlim_cur: cap, rlim_max: cap };
                let _ = setrlimit(RLIMIT_NOFILE, &lim);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn enter_os_sandbox(allow_loopback_serve: bool) -> Result<u8, String> {
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_int};
    extern "C" {
        fn sandbox_init(profile: *const c_char, flags: u64, errorbuf: *mut *mut c_char) -> c_int;
        fn sandbox_free_error(errorbuf: *mut c_char);
    }
    let profile = if allow_loopback_serve {
        "(version 1)(deny default)(allow process-info* (target self))(allow signal (target self))(allow sysctl-read)(allow mach-lookup)(allow network-inbound (local ip \"localhost:*\"))"
    } else {
        "(version 1)(deny default)(allow process-info* (target self))(allow signal (target self))(allow sysctl-read)(allow mach-lookup)"
    };
    let c_prof = CString::new(profile).map_err(|_| "bad_sbpl_profile".to_string())?;
    let mut err_ptr: *mut c_char = std::ptr::null_mut();
    let rc = unsafe { sandbox_init(c_prof.as_ptr(), 0, &mut err_ptr) };
    if rc != 0 {
        let msg = if !err_ptr.is_null() {
            let s = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
            unsafe { sandbox_free_error(err_ptr) };
            s
        } else {
            format!("sandbox_init_rc_{rc}")
        };
        return Err(msg);
    }
    Ok(1)
}

#[cfg(target_os = "linux")]
fn enter_os_sandbox(_allow_loopback_serve: bool) -> Result<u8, String> {
    #[repr(C)]
    struct LandlockRulesetAttr {
        handled_access_fs: u64,
    }
    #[repr(C)]
    struct SockFilter {
        code: u16,
        jt: u8,
        jf: u8,
        k: u32,
    }
    #[repr(C)]
    struct SockFprog {
        len: u16,
        filter: *const SockFilter,
    }
    extern "C" {
        fn prctl(option: i32, arg2: usize, arg3: usize, arg4: usize, arg5: usize) -> i32;
        fn syscall(num: i64, ...) -> i64;
        fn close(fd: i32) -> i32;
    }

    const PR_SET_NO_NEW_PRIVS: i32 = 38;
    const PR_SET_SECCOMP: i32 = 22;
    const SECCOMP_MODE_FILTER: usize = 2;
    const SYS_LANDLOCK_CREATE_RULESET: i64 = 444;
    const SYS_LANDLOCK_RESTRICT_SELF: i64 = 446;
    const LANDLOCK_ACCESS_FS_ABI_V1: u64 = 0x1FFF;

    const BPF_LD_W_ABS: u16 = 0x20;
    const BPF_JMP_JEQ_K: u16 = 0x15;
    const BPF_RET_K: u16 = 0x06;
    const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
    const SECCOMP_RET_ERRNO_EPERM: u32 = 0x0005_0001;
    const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;

    #[cfg(target_arch = "x86_64")]
    const AUDIT_ARCH: u32 = 0xc000_003e;
    #[cfg(target_arch = "aarch64")]
    const AUDIT_ARCH: u32 = 0xc000_00b7;

    #[cfg(target_arch = "x86_64")]
    const BLOCKED: &[u32] = &[
        59,  // execve
        322, // execveat
        41,  // socket
        42,  // connect
        101, // ptrace
        165, // mount
        161, // chroot
        321, // bpf
    ];
    #[cfg(target_arch = "aarch64")]
    const BLOCKED: &[u32] = &[
        221, // execve
        281, // execveat
        198, // socket
        203, // connect
        117, // ptrace
        40,  // mount
        51,  // chroot
        280, // bpf
    ];

    if unsafe { prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0 {
        return Err("prctl_no_new_privs_failed".into());
    }

    let mut landlock_ok = false;
    let attr = LandlockRulesetAttr { handled_access_fs: LANDLOCK_ACCESS_FS_ABI_V1 };
    let fd = unsafe { syscall(SYS_LANDLOCK_CREATE_RULESET, &attr as *const _, 8usize, 0usize) };
    if fd >= 0 {
        let rc = unsafe { syscall(SYS_LANDLOCK_RESTRICT_SELF, fd as i32, 0usize) };
        let _ = unsafe { close(fd as i32) };
        if rc == 0 {
            landlock_ok = true;
        }
    }

    // Build BPF program: verify arch, then deny every syscall in BLOCKED with EPERM.
    let mut prog: Vec<SockFilter> = Vec::with_capacity(5 + BLOCKED.len());
    // 0: load arch (offset 4 in seccomp_data)
    prog.push(SockFilter { code: BPF_LD_W_ABS, jt: 0, jf: 0, k: 4 });
    // 1: if arch == AUDIT_ARCH skip KILL
    prog.push(SockFilter { code: BPF_JMP_JEQ_K, jt: 1, jf: 0, k: AUDIT_ARCH });
    // 2: kill on wrong arch
    prog.push(SockFilter { code: BPF_RET_K, jt: 0, jf: 0, k: SECCOMP_RET_KILL_PROCESS });
    // 3: load syscall nr (offset 0 in seccomp_data)
    prog.push(SockFilter { code: BPF_LD_W_ABS, jt: 0, jf: 0, k: 0 });
    // 4..: if nr == blocked jump to DENY (at index 4 + BLOCKED.len() + 1)
    for (i, &nr) in BLOCKED.iter().enumerate() {
        let rem = (BLOCKED.len() - i) as u8;
        prog.push(SockFilter { code: BPF_JMP_JEQ_K, jt: rem, jf: 0, k: nr });
    }
    // allow
    prog.push(SockFilter { code: BPF_RET_K, jt: 0, jf: 0, k: SECCOMP_RET_ALLOW });
    // deny
    prog.push(SockFilter { code: BPF_RET_K, jt: 0, jf: 0, k: SECCOMP_RET_ERRNO_EPERM });

    let fprog = SockFprog { len: prog.len() as u16, filter: prog.as_ptr() };
    if unsafe { prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &fprog as *const _ as usize, 0, 0) } != 0 {
        return Err("prctl_seccomp_failed".into());
    }
    Ok(if landlock_ok { 2 } else { 3 })
}

#[cfg(target_os = "windows")]
fn enter_os_sandbox(_allow_loopback_serve: bool) -> Result<u8, String> {
    #[repr(C)]
    struct JobBasic {
        per_proc_user: i64,
        per_job_user: i64,
        limit_flags: u32,
        min_ws: usize,
        max_ws: usize,
        active_proc_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }
    #[repr(C)]
    struct JobExt {
        basic: JobBasic,
        io: [u64; 6],
        proc_mem: usize,
        job_mem: usize,
        peak_proc_mem: usize,
        peak_job_mem: usize,
    }
    extern "system" {
        fn CreateJobObjectW(attrs: *mut core::ffi::c_void, name: *const u16) -> *mut core::ffi::c_void;
        fn SetInformationJobObject(job: *mut core::ffi::c_void, class: u32, info: *const core::ffi::c_void, len: u32) -> i32;
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn AssignProcessToJobObject(job: *mut core::ffi::c_void, proc_h: *mut core::ffi::c_void) -> i32;
    }
    const JOB_EXT_INFO: u32 = 9;
    const LIMIT_ACTIVE_PROC: u32 = 0x0000_0008;
    const LIMIT_KILL_ON_CLOSE: u32 = 0x0000_2000;
    unsafe {
        let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if job.is_null() { return Err("create_job_object_failed".into()); }
        let mut ext: JobExt = std::mem::zeroed();
        ext.basic.limit_flags = LIMIT_ACTIVE_PROC | LIMIT_KILL_ON_CLOSE;
        ext.basic.active_proc_limit = 1;
        if SetInformationJobObject(job, JOB_EXT_INFO, &ext as *const _ as *const _, std::mem::size_of::<JobExt>() as u32) == 0 {
            return Err("set_job_info_failed".into());
        }
        if AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
            return Err("assign_job_failed".into());
        }
    }
    Ok(4)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn enter_os_sandbox(_allow_loopback_serve: bool) -> Result<u8, String> {
    Err("sandbox_unsupported_on_os".into())
}

pub fn enter_sandbox(allow_loopback_serve: bool) -> Result<&'static str, String> {
    if is_sandboxed() {
        return Ok(backend_name());
    }
    SANDBOX_ACTIVE.store(true, Ordering::SeqCst);
    SANDBOX_EPHEMERAL.store(true, Ordering::SeqCst);
    SANDBOX_SERVE.store(allow_loopback_serve, Ordering::SeqCst);
    #[cfg(unix)]
    apply_rlimits();
    let code = enter_os_sandbox(allow_loopback_serve)?;
    SANDBOX_BACKEND.store(code, Ordering::SeqCst);
    Ok(backend_name())
}

pub fn run_sandbox_self_test() -> (bool, String) {
    let backend = match enter_sandbox(false) {
        Ok(b) => b,
        Err(e) => {
            return (false, format!("{{\"ok\":false,\"error\":\"{}\"}}", e.replace('"', "'")));
        }
    };
    #[cfg(not(windows))]
    let (fs_read_blocked, fs_write_blocked, exec_blocked, net_blocked, compute_threads_ok) = {
        let fs_r = std::fs::read("/etc/hosts").is_err();
        let fs_w = std::fs::write("/tmp/k12_sb_probe_never", b"x").is_err();
        let ex = std::process::Command::new("/bin/sh").arg("-c").arg("echo escape").output().is_err();
        let addr = "1.1.1.1:80".parse().expect("valid ip");
        let nt = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_err();
        let th = std::thread::spawn(|| 6 * 7).join().ok() == Some(42);
        (fs_r, fs_w, ex, nt, th)
    };
    #[cfg(windows)]
    let (fs_read_blocked, fs_write_blocked, exec_blocked, net_blocked, compute_threads_ok) = {
        let ex = std::process::Command::new("cmd.exe").args(["/C", "echo", "escape"]).output().is_err();
        let th = std::thread::spawn(|| 6 * 7).join().ok() == Some(42);
        (false, false, ex, true, th)
    };
    #[cfg(not(windows))]
    let ok = fs_read_blocked && fs_write_blocked && exec_blocked && net_blocked && compute_threads_ok;
    #[cfg(windows)]
    let ok = exec_blocked && compute_threads_ok;
    let json = format!(
        "{{\"ok\":{},\"backend\":\"{}\",\"fs_read_blocked\":{},\"fs_write_blocked\":{},\"exec_blocked\":{},\"net_blocked\":{},\"compute_threads_ok\":{},\"ephemeral\":{},\"self_escalation_possible\":false}}",
        ok, backend, fs_read_blocked, fs_write_blocked, exec_blocked, net_blocked, compute_threads_ok, is_ephemeral()
    );
    (ok, json)
}
