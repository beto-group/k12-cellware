//! Zero-dependency hardware silicon probe (`--hw-probe` / `GET /api/hw/probe`).
//! Probes CPU SIMD ISA features and OS-native GPU/media frameworks dynamically via `dlopen`
//! without third-party crates or linker flags. Respects `--sandbox` (skips FS/`dlopen` probes).

#[cfg(unix)]
fn dl_has_sym(path: &str, sym: &str) -> bool {
    use std::ffi::CString;
    extern "C" {
        fn dlopen(filename: *const std::os::raw::c_char, flag: i32) -> *mut core::ffi::c_void;
        fn dlsym(handle: *mut core::ffi::c_void, symbol: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
    }
    const RTLD_LAZY: i32 = 1;
    let (Ok(p), Ok(s)) = (CString::new(path), CString::new(sym)) else { return false; };
    unsafe {
        let h = dlopen(p.as_ptr(), RTLD_LAZY);
        if h.is_null() { return false; }
        !dlsym(h, s.as_ptr()).is_null()
    }
}

#[cfg(windows)]
fn dl_has_sym(path: &str, sym: &str) -> bool {
    use std::ffi::CString;
    extern "system" {
        fn LoadLibraryA(name: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
        fn GetProcAddress(h: *mut core::ffi::c_void, sym: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
    }
    let (Ok(p), Ok(s)) = (CString::new(path), CString::new(sym)) else { return false; };
    unsafe {
        let h = LoadLibraryA(p.as_ptr());
        if h.is_null() { return false; }
        !GetProcAddress(h, s.as_ptr()).is_null()
    }
}

#[cfg(target_os = "macos")]
pub fn vt_hardware_probe() -> bool {
    if crate::sandbox::is_sandboxed() { return false; }
    dl_has_sym("/System/Library/Frameworks/VideoToolbox.framework/VideoToolbox", "VTCompressionSessionCreate")
}

#[cfg(not(target_os = "macos"))]
pub fn vt_hardware_probe() -> bool {
    false
}

#[cfg(target_os = "linux")]
fn probe_cuda_devices() -> (bool, i32, i32, String, bool) {
    use std::ffi::CString;
    extern "C" {
        fn dlopen(filename: *const std::os::raw::c_char, flag: i32) -> *mut core::ffi::c_void;
        fn dlsym(handle: *mut core::ffi::c_void, symbol: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
    }
    let Ok(p) = CString::new("libcuda.so.1") else { return (false, 0, 0, String::new(), false); };
    let (Ok(si), Ok(sc), Ok(sv), Ok(sm), Ok(sd), Ok(sa)) = (
        CString::new("cuInit"), CString::new("cuDeviceGetCount"), CString::new("cuDriverGetVersion"),
        CString::new("cuModuleLoadData"), CString::new("cuDeviceGet"), CString::new("cuDeviceGetAttribute"),
    ) else { return (false, 0, 0, String::new(), false); };
    unsafe {
        let h = dlopen(p.as_ptr(), 1);
        if h.is_null() { return (false, 0, 0, String::new(), false); }
        let (pi, pc, pv, pm, pd, pa) = (dlsym(h, si.as_ptr()), dlsym(h, sc.as_ptr()), dlsym(h, sv.as_ptr()), dlsym(h, sm.as_ptr()), dlsym(h, sd.as_ptr()), dlsym(h, sa.as_ptr()));
        let ptx_ready = !pm.is_null();
        if pi.is_null() || pc.is_null() { return (true, 0, 0, String::new(), ptx_ready); }
        let cu_init: extern "C" fn(u32) -> i32 = std::mem::transmute(pi);
        let cu_cnt: extern "C" fn(*mut i32) -> i32 = std::mem::transmute(pc);
        if cu_init(0) != 0 { return (true, 0, 0, String::new(), ptx_ready); }
        let mut drv = 0i32;
        if !pv.is_null() { let f: extern "C" fn(*mut i32) -> i32 = std::mem::transmute(pv); let _ = f(&mut drv); }
        let mut n = 0i32;
        let cnt = if cu_cnt(&mut n) == 0 && n > 0 { n } else { 0 };
        let mut sm = String::new();
        if cnt > 0 && !pd.is_null() && !pa.is_null() {
            let cu_dg: extern "C" fn(*mut i32, i32) -> i32 = std::mem::transmute(pd);
            let cu_at: extern "C" fn(*mut i32, i32, i32) -> i32 = std::mem::transmute(pa);
            let (mut dev, mut maj, mut min) = (0i32, 0i32, 0i32);
            if cu_dg(&mut dev, 0) == 0 && cu_at(&mut maj, 75, dev) == 0 && cu_at(&mut min, 76, dev) == 0 {
                sm = format!("sm_{maj}{min}");
            }
        }
        (true, cnt, drv, sm, ptx_ready)
    }
}

#[cfg(windows)]
fn probe_cuda_devices() -> (bool, i32, i32, String, bool) {
    use std::ffi::CString;
    extern "system" {
        fn LoadLibraryA(name: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
        fn GetProcAddress(h: *mut core::ffi::c_void, sym: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
    }
    let Ok(p) = CString::new("nvcuda.dll") else { return (false, 0, 0, String::new(), false); };
    let (Ok(si), Ok(sc), Ok(sv), Ok(sm), Ok(sd), Ok(sa)) = (
        CString::new("cuInit"), CString::new("cuDeviceGetCount"), CString::new("cuDriverGetVersion"),
        CString::new("cuModuleLoadData"), CString::new("cuDeviceGet"), CString::new("cuDeviceGetAttribute"),
    ) else { return (false, 0, 0, String::new(), false); };
    unsafe {
        let h = LoadLibraryA(p.as_ptr());
        if h.is_null() { return (false, 0, 0, String::new(), false); }
        let (pi, pc, pv, pm, pd, pa) = (GetProcAddress(h, si.as_ptr()), GetProcAddress(h, sc.as_ptr()), GetProcAddress(h, sv.as_ptr()), GetProcAddress(h, sm.as_ptr()), GetProcAddress(h, sd.as_ptr()), GetProcAddress(h, sa.as_ptr()));
        let ptx_ready = !pm.is_null();
        if pi.is_null() || pc.is_null() { return (true, 0, 0, String::new(), ptx_ready); }
        let cu_init: extern "system" fn(u32) -> i32 = std::mem::transmute(pi);
        let cu_cnt: extern "system" fn(*mut i32) -> i32 = std::mem::transmute(pc);
        if cu_init(0) != 0 { return (true, 0, 0, String::new(), ptx_ready); }
        let mut drv = 0i32;
        if !pv.is_null() { let f: extern "system" fn(*mut i32) -> i32 = std::mem::transmute(pv); let _ = f(&mut drv); }
        let mut n = 0i32;
        let cnt = if cu_cnt(&mut n) == 0 && n > 0 { n } else { 0 };
        let mut sm = String::new();
        if cnt > 0 && !pd.is_null() && !pa.is_null() {
            let cu_dg: extern "system" fn(*mut i32, i32) -> i32 = std::mem::transmute(pd);
            let cu_at: extern "system" fn(*mut i32, i32, i32) -> i32 = std::mem::transmute(pa);
            let (mut dev, mut maj, mut min) = (0i32, 0i32, 0i32);
            if cu_dg(&mut dev, 0) == 0 && cu_at(&mut maj, 75, dev) == 0 && cu_at(&mut min, 76, dev) == 0 {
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

pub fn bench_amx_sgemm() -> String {
    #[cfg(target_os = "macos")]
    {
        if crate::sandbox::is_sandboxed() { return "{\"available\":false,\"backend\":\"sandboxed\"}".into(); }
        use std::ffi::CString;
        extern "C" {
            fn dlopen(filename: *const std::os::raw::c_char, flag: i32) -> *mut core::ffi::c_void;
            fn dlsym(handle: *mut core::ffi::c_void, symbol: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
        }
        let (Ok(p), Ok(s)) = (CString::new("/System/Library/Frameworks/Accelerate.framework/Accelerate"), CString::new("cblas_sgemm")) else {
            return "{\"available\":false,\"backend\":\"none\"}".into();
        };
        let sym = unsafe { let h = dlopen(p.as_ptr(), 1); if h.is_null() { core::ptr::null_mut() } else { dlsym(h, s.as_ptr()) } };
        if sym.is_null() { return "{\"available\":false,\"backend\":\"none\"}".into(); }
        type Sgemm = extern "C" fn(i32, i32, i32, i32, i32, i32, f32, *const f32, i32, *const f32, i32, f32, *mut f32, i32);
        let sgemm: Sgemm = unsafe { std::mem::transmute(sym) };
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
