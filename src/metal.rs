//! Pure-Rust `std`-Only Apple Metal GPU Compute Backend (zero crates, zero Xcode build step).
//! Inspired by `whisper.blood` & `llama.blood`: uses `dlopen` on `Metal.framework` and
//! `libobjc.A.dylib` directly at runtime with unified shared memory (`MTLResourceStorageModeShared`).
#![cfg(target_os = "macos")]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::OnceLock;
use std::time::Instant;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MtlSize {
    width: usize,
    height: usize,
    depth: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MatmulParams {
    t_cur: u32,
    in_d: u32,
    out_d: u32,
    act: u32,
    add_res: u32,
}

type Id = *mut c_void;
type Sel = *mut c_void;
type Class = *mut c_void;

type MsgSend0 = extern "C" fn(Id, Sel) -> Id;
type MsgSend1Ptr = extern "C" fn(Id, Sel, *const c_void) -> Id;
type MsgSend1Usize = extern "C" fn(Id, Sel, usize) -> Id;
type MsgSend1Void = extern "C" fn(Id, Sel);
type MsgSend3Lib = extern "C" fn(Id, Sel, Id, Id, *mut Id) -> Id;
type MsgSend2Fn = extern "C" fn(Id, Sel, Id) -> Id;
type MsgSend2Pipe = extern "C" fn(Id, Sel, Id, *mut Id) -> Id;
type MsgSend3Buf = extern "C" fn(Id, Sel, *const c_void, usize, usize) -> Id;
type MsgSendSetBuf = extern "C" fn(Id, Sel, Id, usize, usize);
type MsgSendSetBytes = extern "C" fn(Id, Sel, *const c_void, usize, usize);
type MsgSendSetPipe = extern "C" fn(Id, Sel, Id);
type MsgSendDispatch = extern "C" fn(Id, Sel, MtlSize, MtlSize);
type MsgSendCStr = extern "C" fn(Id, Sel) -> *const c_char;
type MsgSendBufContents = extern "C" fn(Id, Sel) -> *mut c_void;
type CreateDeviceFn = extern "C" fn() -> Id;

const MSL_SRC: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct Params { uint t_cur; uint in_d; uint out_d; uint act; uint add_res; };
kernel void k12_matmul_act(
    device const float* X [[buffer(0)]],
    device const float* W [[buffer(1)]],
    device const float* B [[buffer(2)]],
    device float* Y [[buffer(3)]],
    constant Params& p [[buffer(4)]],
    uint2 gid [[thread_position_in_grid]]) {
    uint o = gid.x;
    uint t = gid.y;
    if (o >= p.out_d || t >= p.t_cur) return;
    float acc = B[o];
    uint xb = t * p.in_d;
    uint wb = o * p.in_d;
    uint i = 0;
    for (; i + 4 <= p.in_d; i += 4) {
        acc += X[xb + i] * W[wb + i]
             + X[xb + i + 1] * W[wb + i + 1]
             + X[xb + i + 2] * W[wb + i + 2]
             + X[xb + i + 3] * W[wb + i + 3];
    }
    for (; i < p.in_d; ++i) {
        acc += X[xb + i] * W[wb + i];
    }
    if (p.act == 1u) {
        acc = max(acc, 0.0f);
    } else if (p.act == 2u) {
        acc = acc / (1.0f + exp(-acc));
    }
    uint yi = t * p.out_d + o;
    if (p.add_res != 0u) {
        Y[yi] += acc;
    } else {
        Y[yi] = acc;
    }
}
"#;

struct ObjcApi {
    msg_send: *const c_void,
    sel_reg: extern "C" fn(*const c_char) -> Sel,
    get_cls: extern "C" fn(*const c_char) -> Class,
}

struct MetalCtx {
    objc: ObjcApi,
    device: Id,
    queue: Id,
    pipeline: Id,
    device_name: String,
}

unsafe impl Send for MetalCtx {}
unsafe impl Sync for MetalCtx {}

static METAL_CTX: OnceLock<Option<MetalCtx>> = OnceLock::new();

#[inline]
unsafe fn sel(objc: &ObjcApi, name: &str) -> Sel {
    let cs = CString::new(name).unwrap();
    (objc.sel_reg)(cs.as_ptr())
}

unsafe fn ns_string(objc: &ObjcApi, text: &str) -> Id {
    let cls_name = CString::new("NSString").unwrap();
    let cls = (objc.get_cls)(cls_name.as_ptr());
    let f: MsgSend1Ptr = std::mem::transmute(objc.msg_send);
    let cs = CString::new(text).unwrap_or_else(|_| CString::new("").unwrap());
    f(cls, sel(objc, "stringWithUTF8String:"), cs.as_ptr() as *const c_void)
}

unsafe fn ns_err_desc(objc: &ObjcApi, err: Id) -> String {
    if err.is_null() { return "unknown_metal_error".into(); }
    let f0: MsgSend0 = std::mem::transmute(objc.msg_send);
    let fc: MsgSendCStr = std::mem::transmute(objc.msg_send);
    let desc = f0(err, sel(objc, "localizedDescription"));
    if desc.is_null() { return "unknown_metal_error".into(); }
    let p = fc(desc, sel(objc, "UTF8String"));
    if p.is_null() { "unknown_metal_error".into() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

unsafe fn release(objc: &ObjcApi, obj: Id) {
    if !obj.is_null() {
        let f: MsgSend1Void = std::mem::transmute(objc.msg_send);
        f(obj, sel(objc, "release"));
    }
}

fn init_metal() -> Option<MetalCtx> {
    unsafe {
        let objc_p = CString::new("/usr/lib/libobjc.A.dylib").ok()?;
        let h_objc = dlopen(objc_p.as_ptr(), 2);
        if h_objc.is_null() { return None; }
        let s_msg = dlsym(h_objc, CString::new("objc_msgSend").ok()?.as_ptr());
        let s_sel = dlsym(h_objc, CString::new("sel_registerName").ok()?.as_ptr());
        let s_cls = dlsym(h_objc, CString::new("objc_getClass").ok()?.as_ptr());
        if s_msg.is_null() || s_sel.is_null() || s_cls.is_null() { return None; }
        let objc = ObjcApi {
            msg_send: s_msg,
            sel_reg: std::mem::transmute(s_sel),
            get_cls: std::mem::transmute(s_cls),
        };

        let mtl_p = CString::new("/System/Library/Frameworks/Metal.framework/Metal").ok()?;
        let h_mtl = dlopen(mtl_p.as_ptr(), 2);
        if h_mtl.is_null() { return None; }
        let s_dev = dlsym(h_mtl, CString::new("MTLCreateSystemDefaultDevice").ok()?.as_ptr());
        if s_dev.is_null() { return None; }
        let create_dev: CreateDeviceFn = std::mem::transmute(s_dev);
        let device = create_dev();
        if device.is_null() { return None; }

        let f0: MsgSend0 = std::mem::transmute(objc.msg_send);
        let fc: MsgSendCStr = std::mem::transmute(objc.msg_send);
        let name_ns = f0(device, sel(&objc, "name"));
        let device_name = if !name_ns.is_null() {
            let p = fc(name_ns, sel(&objc, "UTF8String"));
            if p.is_null() { "Apple Metal".into() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        } else {
            "Apple Metal".into()
        };

        let queue = f0(device, sel(&objc, "newCommandQueue"));
        if queue.is_null() { return None; }

        let src_ns = ns_string(&objc, MSL_SRC);
        let f_lib: MsgSend3Lib = std::mem::transmute(objc.msg_send);
        let mut err: Id = std::ptr::null_mut();
        let lib = f_lib(device, sel(&objc, "newLibraryWithSource:options:error:"), src_ns, std::ptr::null_mut(), &mut err);
        if lib.is_null() {
            let _ = ns_err_desc(&objc, err);
            release(&objc, queue);
            return None;
        }

        let fn_name = ns_string(&objc, "k12_matmul_act");
        let f_fn: MsgSend2Fn = std::mem::transmute(objc.msg_send);
        let mtl_fn = f_fn(lib, sel(&objc, "newFunctionWithName:"), fn_name);
        release(&objc, lib);
        if mtl_fn.is_null() {
            release(&objc, queue);
            return None;
        }

        let f_pipe: MsgSend2Pipe = std::mem::transmute(objc.msg_send);
        let mut err2: Id = std::ptr::null_mut();
        let pipeline = f_pipe(device, sel(&objc, "newComputePipelineStateWithFunction:error:"), mtl_fn, &mut err2);
        release(&objc, mtl_fn);
        if pipeline.is_null() {
            release(&objc, queue);
            return None;
        }

        Some(MetalCtx { objc, device, queue, pipeline, device_name })
    }
}

fn get_ctx() -> Result<&'static MetalCtx, String> {
    METAL_CTX.get_or_init(init_metal).as_ref().ok_or_else(|| "metal_init_failed".into())
}

pub fn matmul_gpu(
    x: &[f32],
    w: &[f32],
    b: &[f32],
    y: &mut [f32],
    t_cur: usize,
    in_d: usize,
    out_d: usize,
    act: u8,
    add_res: bool,
) -> Result<(), String> {
    if t_cur == 0 || in_d == 0 || out_d == 0 { return Ok(()); }
    if x.len() < t_cur * in_d || w.len() < out_d * in_d || b.len() < out_d || y.len() < t_cur * out_d {
        return Err("metal_matmul_shape_err".into());
    }
    let ctx = get_ctx()?;
    let o = &ctx.objc;
    unsafe {
        let f_buf: MsgSend3Buf = std::mem::transmute(o.msg_send);
        let f_buf_empty: MsgSend1Usize = std::mem::transmute(o.msg_send);
        let f0: MsgSend0 = std::mem::transmute(o.msg_send);
        let f_set_pipe: MsgSendSetPipe = std::mem::transmute(o.msg_send);
        let f_set_buf: MsgSendSetBuf = std::mem::transmute(o.msg_send);
        let f_set_bytes: MsgSendSetBytes = std::mem::transmute(o.msg_send);
        let f_disp: MsgSendDispatch = std::mem::transmute(o.msg_send);
        let f_void: MsgSend1Void = std::mem::transmute(o.msg_send);
        let f_ptr: MsgSendBufContents = std::mem::transmute(o.msg_send);

        // Pool wraps temporary Obj-C autoreleased objects inside command buffer lifecycle
        let pool_cls = (o.get_cls)(CString::new("NSAutoreleasePool").unwrap().as_ptr());
        let pool = f0(f0(pool_cls, sel(o, "alloc")), sel(o, "init"));

        let bx = f_buf(ctx.device, sel(o, "newBufferWithBytes:length:options:"), x.as_ptr() as *const c_void, t_cur * in_d * 4, 0);
        let bw = f_buf(ctx.device, sel(o, "newBufferWithBytes:length:options:"), w.as_ptr() as *const c_void, out_d * in_d * 4, 0);
        let bb = f_buf(ctx.device, sel(o, "newBufferWithBytes:length:options:"), b.as_ptr() as *const c_void, out_d * 4, 0);
        let by = if add_res {
            f_buf(ctx.device, sel(o, "newBufferWithBytes:length:options:"), y.as_ptr() as *const c_void, t_cur * out_d * 4, 0)
        } else {
            f_buf(ctx.device, sel(o, "newBufferWithBytes:length:options:"), std::ptr::null(), 0, 0)
        };
        let by = if add_res {
            by
        } else {
            release(o, by);
            let f_len: extern "C" fn(Id, Sel, usize, usize) -> Id = std::mem::transmute(o.msg_send);
            let _ = f_buf_empty;
            f_len(ctx.device, sel(o, "newBufferWithLength:options:"), t_cur * out_d * 4, 0)
        };

        if bx.is_null() || bw.is_null() || bb.is_null() || by.is_null() {
            release(o, bx); release(o, bw); release(o, bb); release(o, by);
            f_void(pool, sel(o, "drain"));
            return Err("metal_buffer_alloc_failed".into());
        }

        let cmd_buf = f0(ctx.queue, sel(o, "commandBuffer"));
        let enc = f0(cmd_buf, sel(o, "computeCommandEncoder"));
        f_set_pipe(enc, sel(o, "setComputePipelineState:"), ctx.pipeline);
        f_set_buf(enc, sel(o, "setBuffer:offset:atIndex:"), bx, 0, 0);
        f_set_buf(enc, sel(o, "setBuffer:offset:atIndex:"), bw, 0, 1);
        f_set_buf(enc, sel(o, "setBuffer:offset:atIndex:"), bb, 0, 2);
        f_set_buf(enc, sel(o, "setBuffer:offset:atIndex:"), by, 0, 3);
        let params = MatmulParams {
            t_cur: t_cur as u32,
            in_d: in_d as u32,
            out_d: out_d as u32,
            act: act as u32,
            add_res: if add_res { 1 } else { 0 },
        };
        f_set_bytes(enc, sel(o, "setBytes:length:atIndex:"), &params as *const _ as *const c_void, std::mem::size_of::<MatmulParams>(), 4);

        let tg_w = out_d.min(16).max(1);
        let tg_h = t_cur.min(16).max(1);
        let grid = MtlSize { width: out_d, height: t_cur, depth: 1 };
        let tg = MtlSize { width: tg_w, height: tg_h, depth: 1 };
        f_disp(enc, sel(o, "dispatchThreads:threadsPerThreadgroup:"), grid, tg);
        f_void(enc, sel(o, "endEncoding"));
        f_void(cmd_buf, sel(o, "commit"));
        f_void(cmd_buf, sel(o, "waitUntilCompleted"));

        let out_ptr = f_ptr(by, sel(o, "contents")) as *const f32;
        if !out_ptr.is_null() {
            std::ptr::copy_nonoverlapping(out_ptr, y.as_mut_ptr(), t_cur * out_d);
        }
        release(o, bx);
        release(o, bw);
        release(o, bb);
        release(o, by);
        f_void(pool, sel(o, "drain"));
    }
    Ok(())
}

pub fn gpu_bench() -> String {
    let ctx = match get_ctx() {
        Ok(c) => c,
        Err(e) => return format!("{{\"ok\":false,\"error\":\"{e}\"}}"),
    };
    let (t_cur, in_d, out_d) = (512usize, 512usize, 1024usize);
    let mut x = vec![0.0f32; t_cur * in_d];
    let mut w = vec![0.0f32; out_d * in_d];
    let mut b = vec![0.0f32; out_d];
    for (i, v) in x.iter_mut().enumerate() { *v = ((i % 97) as f32 - 48.0) * 0.01; }
    for (i, v) in w.iter_mut().enumerate() { *v = ((i % 89) as f32 - 44.0) * 0.01; }
    for (i, v) in b.iter_mut().enumerate() { *v = ((i % 13) as f32 - 6.0) * 0.02; }

    let mut y_cpu = vec![0.0f32; t_cur * out_d];
    let mut y_gpu = vec![0.0f32; t_cur * out_d];

    // Warmup GPU pipeline
    let _ = matmul_gpu(&x[..16 * in_d], &w[..64 * in_d], &b[..64], &mut y_gpu[..16 * 64], 16, in_d, 64, 2, false);

    let tc0 = Instant::now();
    let mut tb = 0usize;
    while tb < t_cur {
        let lanes = (t_cur - tb).min(8);
        for o in 0..out_d {
            let wrow = &w[o * in_d..(o + 1) * in_d];
            let bo = b[o];
            for lane in 0..lanes {
                let t = tb + lane;
                let acc = bo + crate::voice::dot_f32(&x[t * in_d..(t + 1) * in_d], wrow);
                y_cpu[t * out_d + o] = acc / (1.0 + (-acc).exp());
            }
        }
        tb += 8;
    }
    let cpu_ms = tc0.elapsed().as_secs_f64() * 1000.0;

    let tg0 = Instant::now();
    if let Err(e) = matmul_gpu(&x, &w, &b, &mut y_gpu, t_cur, in_d, out_d, 2, false) {
        return format!("{{\"ok\":false,\"error\":\"{e}\"}}");
    }
    let gpu_ms = tg0.elapsed().as_secs_f64() * 1000.0;

    let mut max_err = 0.0f32;
    for (a, c) in y_cpu.iter().zip(y_gpu.iter()) {
        let d = (a - c).abs();
        if d > max_err { max_err = d; }
    }
    let speedup = if gpu_ms > 0.0 { cpu_ms / gpu_ms } else { 0.0 };
    let parity_ok = max_err < 1e-3;
    let esc_dev = ctx.device_name.replace('"', "\\\"");
    format!(
        "{{\"ok\":true,\"device\":\"{esc_dev}\",\"shape\":\"{t_cur}x{in_d}x{out_d}\",\"cpu_ms\":{cpu_ms:.2},\"gpu_ms\":{gpu_ms:.2},\"speedup_x\":{speedup:.2},\"max_abs_err\":{max_err:.6},\"parity_ok\":{parity_ok}}}"
    )
}
