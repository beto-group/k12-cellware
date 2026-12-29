//! Zero-dependency hardware silicon probe (`--hw-probe` / `GET /api/hw/probe`).
//! Probes CPU SIMD ISA features and OS-native GPU/media frameworks dynamically via `dlopen`
//! without third-party crates or linker flags. Respects `--sandbox` (skips FS/`dlopen` probes).

#[cfg(unix)]
fn dl_open_lib(path: &str) -> *mut core::ffi::c_void {
    extern "C" { fn dlopen(f: *const std::os::raw::c_char, flag: i32) -> *mut core::ffi::c_void; }
    std::ffi::CString::new(path).map(|p| unsafe { dlopen(p.as_ptr(), 1) }).unwrap_or(core::ptr::null_mut())
}
#[cfg(unix)]
fn dl_sym(h: *mut core::ffi::c_void, sym: &str) -> *mut core::ffi::c_void {
    extern "C" { fn dlsym(h: *mut core::ffi::c_void, s: *const std::os::raw::c_char) -> *mut core::ffi::c_void; }
    if h.is_null() { return core::ptr::null_mut(); }
    std::ffi::CString::new(sym).map(|s| unsafe { dlsym(h, s.as_ptr()) }).unwrap_or(core::ptr::null_mut())
}
#[cfg(windows)]
fn dl_open_lib(path: &str) -> *mut core::ffi::c_void {
    extern "system" { fn LoadLibraryA(n: *const std::os::raw::c_char) -> *mut core::ffi::c_void; }
    std::ffi::CString::new(path).map(|p| unsafe { LoadLibraryA(p.as_ptr()) }).unwrap_or(core::ptr::null_mut())
}
#[cfg(windows)]
fn dl_sym(h: *mut core::ffi::c_void, sym: &str) -> *mut core::ffi::c_void {
    extern "system" { fn GetProcAddress(h: *mut core::ffi::c_void, s: *const std::os::raw::c_char) -> *mut core::ffi::c_void; }
    if h.is_null() { return core::ptr::null_mut(); }
    std::ffi::CString::new(sym).map(|s| unsafe { GetProcAddress(h, s.as_ptr()) }).unwrap_or(core::ptr::null_mut())
}
fn dl_has_sym(path: &str, sym: &str) -> bool { !dl_sym(dl_open_lib(path), sym).is_null() }

#[cfg(target_os = "macos")]
pub fn vt_hardware_probe() -> bool {
    !crate::sandbox::is_sandboxed() && dl_has_sym("/System/Library/Frameworks/VideoToolbox.framework/VideoToolbox", "VTCompressionSessionCreate")
}
#[cfg(not(target_os = "macos"))]
pub fn vt_hardware_probe() -> bool { false }

#[cfg(any(target_os = "linux", windows))]
fn probe_cuda_devices() -> (bool, i32, i32, String, bool) {
    let lib = if cfg!(windows) { "nvcuda.dll" } else { "libcuda.so.1" };
    let h = dl_open_lib(lib);
    if h.is_null() { return (false, 0, 0, String::new(), false); }
    let (pi, pc, pv, pm, pd, pa) = (dl_sym(h, "cuInit"), dl_sym(h, "cuDeviceGetCount"), dl_sym(h, "cuDriverGetVersion"), dl_sym(h, "cuModuleLoadData"), dl_sym(h, "cuDeviceGet"), dl_sym(h, "cuDeviceGetAttribute"));
    let ptx_ready = !pm.is_null();
    if pi.is_null() || pc.is_null() { return (true, 0, 0, String::new(), ptx_ready); }
    unsafe {
        #[cfg(unix)] type CuInit = extern "C" fn(u32) -> i32;
        #[cfg(unix)] type CuInt = extern "C" fn(*mut i32) -> i32;
        #[cfg(unix)] type CuDg = extern "C" fn(*mut i32, i32) -> i32;
        #[cfg(unix)] type CuAt = extern "C" fn(*mut i32, i32, i32) -> i32;
        #[cfg(windows)] type CuInit = extern "system" fn(u32) -> i32;
        #[cfg(windows)] type CuInt = extern "system" fn(*mut i32) -> i32;
        #[cfg(windows)] type CuDg = extern "system" fn(*mut i32, i32) -> i32;
        #[cfg(windows)] type CuAt = extern "system" fn(*mut i32, i32, i32) -> i32;
        if std::mem::transmute::<_, CuInit>(pi)(0) != 0 { return (true, 0, 0, String::new(), ptx_ready); }
        let mut drv = 0i32;
        if !pv.is_null() { let _ = std::mem::transmute::<_, CuInt>(pv)(&mut drv); }
        let mut n = 0i32;
        let cnt = if std::mem::transmute::<_, CuInt>(pc)(&mut n) == 0 && n > 0 { n } else { 0 };
        let mut sm = String::new();
        if cnt > 0 && !pd.is_null() && !pa.is_null() {
            let (mut dev, mut maj, mut min) = (0i32, 0i32, 0i32);
            if std::mem::transmute::<_, CuDg>(pd)(&mut dev, 0) == 0 && std::mem::transmute::<_, CuAt>(pa)(&mut maj, 75, dev) == 0 && std::mem::transmute::<_, CuAt>(pa)(&mut min, 76, dev) == 0 {
                sm = format!("sm_{maj}{min}");
            }
        }
        (true, cnt, drv, sm, ptx_ready)
    }
}

pub fn cpu_simd_name() -> &'static str {
    #[cfg(target_arch = "x86_64")]
    {
        if std::is_x86_feature_detected!("avx512f") { "avx512f" }
        else if std::is_x86_feature_detected!("avx2") { "avx2-maddubs" }
        else if std::is_x86_feature_detected!("sse4.2") { "sse4.2" }
        else { "scalar-i8" }
    }
    #[cfg(target_arch = "aarch64")]
    {
        let dp = std::arch::is_aarch64_feature_detected!("dotprod");
        let i8m = std::arch::is_aarch64_feature_detected!("i8mm");
        if dp && i8m { "neon-dotprod-i8mm" }
        else if dp { "neon-dotprod" }
        else { "neon-vmull" }
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    { "scalar-i8" }
}

pub fn hw_probe_json() -> String {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let sb = crate::sandbox::is_sandboxed();
    let cpu_simd = cpu_simd_name();

    let (apple_vt, apple_metal, apple_amx) = {
        #[cfg(target_os = "macos")]
        {
            if sb { (false, false, false) } else {
                (
                    dl_has_sym("/System/Library/Frameworks/VideoToolbox.framework/VideoToolbox", "VTCompressionSessionCreate"),
                    dl_has_sym("/System/Library/Frameworks/Metal.framework/Metal", "MTLCreateSystemDefaultDevice"),
                    dl_has_sym("/System/Library/Frameworks/Accelerate.framework/Accelerate", "cblas_sgemm"),
                )
            }
        }
        #[cfg(not(target_os = "macos"))]
        { (false, false, false) }
    };

    let (nvidia_cuda, cuda_devices, cuda_drv, cuda_sm, cuda_ptx, nvidia_nvenc, linux_vaapi) = {
        #[cfg(target_os = "linux")]
        {
            if sb { (false, 0, 0, String::new(), false, false, false) } else {
                let (cu, nd, dv, sm, pt) = probe_cuda_devices();
                let nv = dl_has_sym("libnvidia-encode.so.1", "NvEncodeAPICreateInstance");
                let va = std::path::Path::new("/dev/dri/renderD128").exists();
                (cu, nd, dv, sm, pt, nv, va)
            }
        }
        #[cfg(windows)]
        {
            if sb { (false, 0, 0, String::new(), false, false, false) } else {
                let (cu, nd, dv, sm, pt) = probe_cuda_devices();
                let nv = dl_has_sym("nvEncodeAPI64.dll", "NvEncodeAPICreateInstance");
                (cu, nd, dv, sm, pt, nv, false)
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        { (false, 0, 0, String::new(), false, false, false) }
    };

    let active_llm = {
        #[cfg(target_arch = "x86_64")]
        { if std::is_x86_feature_detected!("avx2") { "avx2-maddubs" } else { "scalar-i8" } }
        #[cfg(target_arch = "aarch64")]
        { if std::arch::is_aarch64_feature_detected!("dotprod") { "neon-dotprod" } else { "neon-vmull" } }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        { "scalar-i8" }
    };

    let rec_llm = if nvidia_cuda && cuda_devices > 0 {
        "nvidia-cu12"
    } else if apple_metal && apple_amx {
        "apple-metal-amx"
    } else {
        active_llm
    };

    let rec_video = if os == "macos" && apple_vt {
        "apple-silicon-vt"
    } else if nvidia_nvenc {
        "nvidia-cu12-nvenc"
    } else if os == "linux" && linux_vaapi {
        "linux-vaapi"
    } else if arch == "aarch64" {
        "arm64-cpu-simd"
    } else {
        "x86-cpu-simd"
    };

    format!(
        "{{\"ok\":true,\"os\":\"{os}\",\"arch\":\"{arch}\",\"cores\":{cores},\"sandboxed\":{sb},\"cpu_simd\":\"{cpu_simd}\",\"active_llm_kernel\":\"{active_llm}\",\"apple_videotoolbox\":{apple_vt},\"apple_metal\":{apple_metal},\"apple_amx_accelerate\":{apple_amx},\"nvidia_cuda\":{nvidia_cuda},\"cuda_devices\":{cuda_devices},\"cuda_driver_ver\":{cuda_drv},\"cuda_sm\":\"{cuda_sm}\",\"cuda_ptx_ready\":{cuda_ptx},\"nvidia_nvenc\":{nvidia_nvenc},\"linux_vaapi\":{linux_vaapi},\"recommended_llm_backend\":\"{rec_llm}\",\"recommended_video_target\":\"{rec_video}\"}}"
    )
}

#[cfg(target_os = "macos")]
fn amx_sgemm_fn() -> Option<extern "C" fn(i32, i32, i32, i32, i32, i32, f32, *const f32, i32, *const f32, i32, f32, *mut f32, i32)> {
    static PTR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    if crate::sandbox::is_sandboxed() { return None; }
    let addr = *PTR.get_or_init(|| {
        dl_sym(dl_open_lib("/System/Library/Frameworks/Accelerate.framework/Accelerate"), "cblas_sgemm") as usize
    });
    if addr == 0 { None } else { Some(unsafe { std::mem::transmute(addr) }) }
}
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn amx_sgemm_rowmajor(m: usize, n: usize, k: usize, a: &[f32], b_t: &[f32], c: &mut [f32]) -> bool {
    #[cfg(target_os = "macos")]
    {
        let Some(sgemm) = amx_sgemm_fn() else { return false; };
        sgemm(101, 111, 112, m as i32, n as i32, k as i32, 1.0, a.as_ptr(), k as i32, b_t.as_ptr(), k as i32, 0.0, c.as_mut_ptr(), n as i32);
        true
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = (m, n, k, a, b_t, c); false }
}
pub fn bench_amx_sgemm() -> String {
    #[cfg(target_os = "macos")]
    {
        let Some(sgemm) = amx_sgemm_fn() else { return "{\"available\":false,\"backend\":\"sandboxed_or_missing\"}".into(); };
        const N: usize = 256;
        let (mut a, mut b, mut c_ref, mut c_amx) = (vec![0.0f32; N * N], vec![0.0f32; N * N], vec![0.0f32; N * N], vec![0.0f32; N * N]);
        let mut rng = 0x9e37_79b9_7f4a_7c15u64;
        for i in 0..N * N { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; a[i] = ((rng & 0xff) as f32 - 128.0) / 128.0; b[i] = (((rng >> 8) & 0xff) as f32 - 128.0) / 128.0; }
        let t0 = std::time::Instant::now();
        for i in 0..N { for k in 0..N { let aik = std::hint::black_box(a[i * N + k]); for j in 0..N { c_ref[i * N + j] += aik * b[k * N + j]; } } }
        std::hint::black_box(&c_ref);
        let sc_us = t0.elapsed().as_micros().max(1) as f64;
        sgemm(101, 111, 111, N as i32, N as i32, N as i32, 1.0, a.as_ptr(), N as i32, b.as_ptr(), N as i32, 0.0, c_amx.as_mut_ptr(), N as i32);
        let t1 = std::time::Instant::now();
        for _ in 0..16 { sgemm(101, 111, 111, N as i32, N as i32, N as i32, 1.0, std::hint::black_box(a.as_ptr()), N as i32, std::hint::black_box(b.as_ptr()), N as i32, 0.0, std::hint::black_box(c_amx.as_mut_ptr()), N as i32); }
        let amx_us = (t1.elapsed().as_micros().max(1) as f64) / 16.0;
        let max_err = c_ref.iter().zip(c_amx.iter()).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
        let gflops = (2.0 * (N as f64).powi(3)) / (amx_us * 1e-6) / 1e9;
        format!("{{\"available\":true,\"backend\":\"apple-amx-cblas\",\"dim\":{N},\"exact_match\":{},\"max_abs_err\":{max_err:.6},\"scalar_us\":{sc_us:.0},\"amx_us\":{amx_us:.1},\"speedup_x\":{:.2},\"gflops\":{gflops:.1}}}", max_err < 1e-3, sc_us / amx_us)
    }
    #[cfg(not(target_os = "macos"))]
    { "{\"available\":false,\"backend\":\"none\"}".into() }
}
#[allow(dead_code)]
pub fn cuda_launch_ptx_smoke(ptx: &str) -> String {
    #[cfg(any(target_os = "linux", windows))]
    {
        if crate::sandbox::is_sandboxed() { return "{\"ok\":false,\"reason\":\"sandboxed\"}".into(); }
        let lib = if cfg!(windows) { "nvcuda.dll" } else { "libcuda.so.1" };
        let h = dl_open_lib(lib);
        if h.is_null() { return "{\"ok\":false,\"reason\":\"no_cuda_device\"}".into(); }
        let (pi, pc, pd, px, pm, pf, pu, py) = (dl_sym(h, "cuInit"), dl_sym(h, "cuDeviceGetCount"), dl_sym(h, "cuDeviceGet"), dl_sym(h, "cuCtxCreate_v2"), dl_sym(h, "cuModuleLoadData"), dl_sym(h, "cuModuleGetFunction"), dl_sym(h, "cuModuleUnload"), dl_sym(h, "cuCtxDestroy_v2"));
        if [pi, pc, pd, px, pm, pf, pu, py].iter().any(|p| p.is_null()) { return "{\"ok\":false,\"reason\":\"missing_cuda_syms\"}".into(); }
        let Ok(ptx_c) = std::ffi::CString::new(ptx) else { return "{\"ok\":false,\"reason\":\"bad_ptx\"}".into(); };
        let Ok(fn_c) = std::ffi::CString::new("k12_q4_dot_i8") else { return "{\"ok\":false,\"reason\":\"bad_name\"}".into(); };
        unsafe {
            #[cfg(unix)] type Cu1<T> = extern "C" fn(T) -> i32;
            #[cfg(unix)] type Cu2<A, B> = extern "C" fn(A, B) -> i32;
            #[cfg(unix)] type Cu3<A, B, C> = extern "C" fn(A, B, C) -> i32;
            #[cfg(windows)] type Cu1<T> = extern "system" fn(T) -> i32;
            #[cfg(windows)] type Cu2<A, B> = extern "system" fn(A, B) -> i32;
            #[cfg(windows)] type Cu3<A, B, C> = extern "system" fn(A, B, C) -> i32;
            if std::mem::transmute::<_, Cu1<u32>>(pi)(0) != 0 { return "{\"ok\":false,\"reason\":\"no_cuda_device\"}".into(); }
            let mut n = 0i32;
            if std::mem::transmute::<_, Cu1<*mut i32>>(pc)(&mut n) != 0 || n <= 0 { return "{\"ok\":false,\"reason\":\"no_cuda_device\"}".into(); }
            let (mut dev, mut ctx, mut modu, mut func) = (0i32, core::ptr::null_mut::<core::ffi::c_void>(), core::ptr::null_mut::<core::ffi::c_void>(), core::ptr::null_mut::<core::ffi::c_void>());
            if std::mem::transmute::<_, Cu2<*mut i32, i32>>(pd)(&mut dev, 0) != 0 || std::mem::transmute::<_, Cu3<*mut *mut core::ffi::c_void, u32, i32>>(px)(&mut ctx, 0, dev) != 0 { return "{\"ok\":false,\"reason\":\"ctx_failed\"}".into(); }
            let loaded = std::mem::transmute::<_, Cu2<*mut *mut core::ffi::c_void, *const std::os::raw::c_char>>(pm)(&mut modu, ptx_c.as_ptr()) == 0;
            let kfound = loaded && std::mem::transmute::<_, Cu3<*mut *mut core::ffi::c_void, *mut core::ffi::c_void, *const std::os::raw::c_char>>(pf)(&mut func, modu, fn_c.as_ptr()) == 0;
            if loaded { let _ = std::mem::transmute::<_, Cu1<*mut core::ffi::c_void>>(pu)(modu); }
            let _ = std::mem::transmute::<_, Cu1<*mut core::ffi::c_void>>(py)(ctx);
            format!("{{\"ok\":{kfound},\"loaded\":{loaded},\"kernel_found\":{kfound}}}")
        }
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    { let _ = ptx; "{\"ok\":false,\"reason\":\"no_cuda_device\"}".into() }
}
fn jit_verify_safe(code: &[u8]) -> Result<(), String> {
    if crate::sandbox::is_sandboxed() { return Err("jit_disabled_in_sandbox".into()); }
    if code.is_empty() || code.len() > 256 { return Err("jit_bad_size".into()); }
    #[cfg(target_arch = "aarch64")]
    {
        if code.len() % 4 != 0 { return Err("jit_unaligned_arm64".into()); }
        if !code.ends_with(&[0xc0, 0x03, 0x5f, 0xd6]) { return Err("jit_missing_ret".into()); }
        if code.chunks_exact(4).any(|w| w == [0x01, 0x00, 0x00, 0xd4]) { return Err("jit_forbidden_svc".into()); }
    }
    #[cfg(target_arch = "x86_64")]
    {
        if *code.last().unwrap_or(&0) != 0xc3 { return Err("jit_missing_ret".into()); }
        if code.windows(2).any(|w| matches!(w, [0x0f, 0x05] | [0xcd, 0x80] | [0x0f, 0x34])) { return Err("jit_forbidden_syscall".into()); }
    }
    Ok(())
}
#[cfg(any(all(target_os = "macos", target_arch = "aarch64"), all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")), all(windows, target_arch = "x86_64")))]
fn jit_with_mapped<R>(code: &[u8], f: impl FnOnce(extern "C" fn(i64, i64) -> i64) -> R) -> Result<R, String> {
    jit_verify_safe(code)?;
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    unsafe {
        extern "C" {
            fn mmap(a: *mut core::ffi::c_void, l: usize, p: i32, f: i32, fd: i32, o: i64) -> *mut core::ffi::c_void;
            fn munmap(a: *mut core::ffi::c_void, l: usize) -> i32;
            fn pthread_jit_write_protect_np(enabled: i32);
            fn sys_icache_invalidate(start: *mut core::ffi::c_void, len: usize);
        }
        let p = mmap(core::ptr::null_mut(), 4096, 7, 0x1802, -1, 0);
        if p as isize == -1 { return Err("jit_mmap_failed".into()); }
        pthread_jit_write_protect_np(0);
        core::ptr::copy_nonoverlapping(code.as_ptr(), p as *mut u8, code.len());
        sys_icache_invalidate(p, code.len());
        pthread_jit_write_protect_np(1);
        let r = f(std::mem::transmute(p));
        let _ = munmap(p, 4096);
        Ok(r)
    }
    #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
    unsafe {
        extern "C" {
            fn mmap(a: *mut core::ffi::c_void, l: usize, p: i32, f: i32, fd: i32, o: i64) -> *mut core::ffi::c_void;
            fn mprotect(a: *mut core::ffi::c_void, l: usize, p: i32) -> i32;
            fn munmap(a: *mut core::ffi::c_void, l: usize) -> i32;
        }
        let p = mmap(core::ptr::null_mut(), 4096, 3, 0x22, -1, 0);
        if p as isize == -1 { return Err("jit_mmap_failed".into()); }
        core::ptr::copy_nonoverlapping(code.as_ptr(), p as *mut u8, code.len());
        #[cfg(target_arch = "aarch64")]
        {
            let mut addr = p as usize;
            let end = addr + code.len();
            while addr < end { core::arch::asm!("dc cvau, {0}", "ic ivau, {0}", in(reg) addr); addr += 64; }
            core::arch::asm!("dsb ish", "isb");
        }
        if mprotect(p, 4096, 5) != 0 { let _ = munmap(p, 4096); return Err("jit_mprotect_failed".into()); }
        let r = f(std::mem::transmute(p));
        let _ = munmap(p, 4096);
        Ok(r)
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    unsafe {
        extern "system" {
            fn VirtualAlloc(a: *mut core::ffi::c_void, s: usize, t: u32, p: u32) -> *mut core::ffi::c_void;
            fn VirtualProtect(a: *mut core::ffi::c_void, s: usize, np: u32, op: *mut u32) -> i32;
            fn VirtualFree(a: *mut core::ffi::c_void, s: usize, t: u32) -> i32;
        }
        let mut wrap = Vec::with_capacity(code.len() + 12);
        wrap.extend_from_slice(&[0x57, 0x56, 0x48, 0x89, 0xcf, 0x48, 0x89, 0xd6]);
        wrap.extend_from_slice(&code[..code.len() - 1]);
        wrap.extend_from_slice(&[0x5e, 0x5f, 0xc3]);
        let p = VirtualAlloc(core::ptr::null_mut(), 4096, 0x3000, 0x04);
        if p.is_null() { return Err("jit_valloc_failed".into()); }
        core::ptr::copy_nonoverlapping(wrap.as_ptr(), p as *mut u8, wrap.len());
        let mut old = 0u32;
        if VirtualProtect(p, 4096, 0x20, &mut old) == 0 { let _ = VirtualFree(p, 0, 0x8000); return Err("jit_vprotect_failed".into()); }
        let r = f(std::mem::transmute(p));
        let _ = VirtualFree(p, 0, 0x8000);
        Ok(r)
    }
}
pub fn jit_exec_i64_2(code: &[u8], a: i64, b: i64) -> Result<i64, String> {
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")), all(windows, target_arch = "x86_64")))]
    { jit_with_mapped(code, |g| g(a, b)) }
    #[cfg(not(any(all(target_os = "macos", target_arch = "aarch64"), all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")), all(windows, target_arch = "x86_64"))))]
    { let _ = (code, a, b); Err("jit_unsupported_platform".into()) }
}
pub fn bench_jit_native() -> String {
    if crate::sandbox::is_sandboxed() { return "{\"ok\":false,\"reason\":\"jit_disabled_in_sandbox\"}".into(); }
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")), all(windows, target_arch = "x86_64")))]
    {
        #[cfg(target_arch = "aarch64")] let code: &[u8] = &[0x00, 0x7c, 0x01, 0x9b, 0xc0, 0x03, 0x5f, 0xd6];
        #[cfg(target_arch = "x86_64")] let code: &[u8] = &[0x48, 0x89, 0xf8, 0x48, 0x0f, 0xaf, 0xc6, 0xc3];
        let iters = 100_000usize;
        match jit_with_mapped(code, |g| {
            let sample = g(6, 7);
            let t0 = std::time::Instant::now();
            let mut acc = 0i64;
            for i in 0..iters as i64 { acc = acc.wrapping_add(g(std::hint::black_box(i), std::hint::black_box(7))); }
            std::hint::black_box(acc);
            (sample, t0.elapsed().as_nanos().max(1))
        }) {
            Ok((sample, ns)) => format!("{{\"ok\":true,\"arch\":\"{}\",\"exact_match\":{},\"sample_6x7\":{sample},\"iters\":{iters},\"total_us\":{},\"ns_per_call\":{:.2}}}", std::env::consts::ARCH, sample == 42, ns / 1000, ns as f64 / iters as f64),
            Err(e) => format!("{{\"ok\":false,\"reason\":\"{e}\"}}"),
        }
    }
    #[cfg(not(any(all(target_os = "macos", target_arch = "aarch64"), all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")), all(windows, target_arch = "x86_64"))))]
    { "{\"ok\":false,\"reason\":\"jit_unsupported_platform\"}".into() }
}
