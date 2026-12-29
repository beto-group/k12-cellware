//! Minimal zero-dependency VideoToolbox hardware probe via macOS `dlopen` C-ABI.
//! Compiles on all platforms with plain `rustc --edition 2021`; probes Apple Silicon
//! `VideoToolbox.framework` dynamically without external crates or linker flags.

#[cfg(target_os = "macos")]
pub fn vt_hardware_probe() -> bool {
    use std::ffi::CString;
    extern "C" {
        fn dlopen(filename: *const i8, flag: i32) -> *mut core::ffi::c_void;
        fn dlsym(handle: *mut core::ffi::c_void, symbol: *const i8) -> *mut core::ffi::c_void;
    }
    const RTLD_LAZY: i32 = 1;
    let Ok(path) = CString::new("/System/Library/Frameworks/VideoToolbox.framework/VideoToolbox") else {
        return false;
    };
    let Ok(sym) = CString::new("VTCompressionSessionCreate") else {
        return false;
    };
    unsafe {
        let h = dlopen(path.as_ptr(), RTLD_LAZY);
        if h.is_null() { return false; }
        let p = dlsym(h, sym.as_ptr());
        !p.is_null()
    }
}

#[cfg(not(target_os = "macos"))]
pub fn vt_hardware_probe() -> bool {
    false
}
