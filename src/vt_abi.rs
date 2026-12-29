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
fn probe_cuda_devices() -> (bool, i32) {
    use std::ffi::CString;
    extern "C" {
        fn dlopen(filename: *const std::os::raw::c_char, flag: i32) -> *mut core::ffi::c_void;
        fn dlsym(handle: *mut core::ffi::c_void, symbol: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
    }
    const RTLD_LAZY: i32 = 1;
    let Ok(p) = CString::new("libcuda.so.1") else { return (false, 0); };
    let (Ok(s_init), Ok(s_cnt)) = (CString::new("cuInit"), CString::new("cuDeviceGetCount")) else {
        return (false, 0);
    };
    unsafe {
        let h = dlopen(p.as_ptr(), RTLD_LAZY);
        if h.is_null() { return (false, 0); }
        let p_init = dlsym(h, s_init.as_ptr());
        let p_cnt = dlsym(h, s_cnt.as_ptr());
        if p_init.is_null() || p_cnt.is_null() { return (true, 0); }
        let cu_init: extern "C" fn(u32) -> i32 = std::mem::transmute(p_init);
        let cu_cnt: extern "C" fn(*mut i32) -> i32 = std::mem::transmute(p_cnt);
        if cu_init(0) != 0 { return (true, 0); }
        let mut n: i32 = 0;
        if cu_cnt(&mut n) == 0 && n > 0 { (true, n) } else { (true, 0) }
    }
}

#[cfg(windows)]
fn probe_cuda_devices() -> (bool, i32) {
    use std::ffi::CString;
    extern "system" {
        fn LoadLibraryA(name: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
        fn GetProcAddress(h: *mut core::ffi::c_void, sym: *const std::os::raw::c_char) -> *mut core::ffi::c_void;
    }
    let Ok(p) = CString::new("nvcuda.dll") else { return (false, 0); };
    let (Ok(s_init), Ok(s_cnt)) = (CString::new("cuInit"), CString::new("cuDeviceGetCount")) else {
        return (false, 0);
    };
    unsafe {
        let h = LoadLibraryA(p.as_ptr());
        if h.is_null() { return (false, 0); }
        let p_init = GetProcAddress(h, s_init.as_ptr());
        let p_cnt = GetProcAddress(h, s_cnt.as_ptr());
        if p_init.is_null() || p_cnt.is_null() { return (true, 0); }
        let cu_init: extern "system" fn(u32) -> i32 = std::mem::transmute(p_init);
        let cu_cnt: extern "system" fn(*mut i32) -> i32 = std::mem::transmute(p_cnt);
        if cu_init(0) != 0 { return (true, 0); }
        let mut n: i32 = 0;
        if cu_cnt(&mut n) == 0 && n > 0 { (true, n) } else { (true, 0) }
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

    let (nvidia_cuda, cuda_devices, nvidia_nvenc, linux_vaapi) = {
        #[cfg(target_os = "linux")]
        {
            if sb { (false, 0, false, false) } else {
                let (cu, nd) = probe_cuda_devices();
                let nv = dl_has_sym("libnvidia-encode.so.1", "NvEncodeAPICreateInstance");
                let va = std::path::Path::new("/dev/dri/renderD128").exists();
                (cu, nd, nv, va)
            }
        }
        #[cfg(windows)]
        {
            if sb { (false, 0, false, false) } else {
                let (cu, nd) = probe_cuda_devices();
                let nv = dl_has_sym("nvEncodeAPI64.dll", "NvEncodeAPICreateInstance");
                (cu, nd, nv, false)
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        { (false, 0, false, false) }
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
        "{{\"ok\":true,\"os\":\"{os}\",\"arch\":\"{arch}\",\"cores\":{cores},\"sandboxed\":{sb},\"cpu_simd\":\"{cpu_simd}\",\"active_llm_kernel\":\"{active_llm}\",\"apple_videotoolbox\":{apple_vt},\"apple_metal\":{apple_metal},\"apple_amx_accelerate\":{apple_amx},\"nvidia_cuda\":{nvidia_cuda},\"cuda_devices\":{cuda_devices},\"nvidia_nvenc\":{nvidia_nvenc},\"linux_vaapi\":{linux_vaapi},\"recommended_llm_backend\":\"{rec_llm}\",\"recommended_video_target\":\"{rec_video}\"}}"
    )
}
