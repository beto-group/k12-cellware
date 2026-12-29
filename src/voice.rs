//! K12 Pure-Rust Zero-Python Zero-Whisper Voice Microkernel (`std`-only, zero external crates, zero domain tables).
//! All domain policy lives inside Sphere-12 K12 grids (`VC12`, `VC12_CTC`, `VC12_LEX`, `VC12_PHON`, `VC12_DNA`, `AS12`):
//! - `VC12_CTC`: 1,025-token SentencePiece CTC vocab, blank/duplicate collapse, punctuation cleanup.
//! - `VC12_LEX`: Phonetic consonant-skeleton + edit-distance grounding against page/caption proper nouns.
//! - `VC12_PHON`: Kokoro 114-entry IPA vocab, affricate normalization, fallback G2P, full-length sentence chunker.
//! - `VC12_DNA`: Speaker anchor coordinates & Gaussian style-blend planner.
//! - `VC12`: URL resolution (`BR12_NET`), host policy (`TL12`), strict-audio policy, `AS12` commit orchestration.
//! This file performs only generic ONNX Runtime v17 `dlopen` FFI, 512-pt Radix-2 FFT + NeMo-80 Slaney log-mel,
//! single-pass Parakeet CTC encoder inference, on-demand uncompressed ZIP `.npy` loading, autocorrelation f0 +
//! Goertzel 12-band DSP, `ffmpeg`/`curl -4`/`espeak-ng` piping, multi-chunk Kokoro TTS, and RIFF PCM_16 WAV encoding.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::fs;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::vm::{b64_encode, json_parse, GridFabric, GridVal};

#[cfg(unix)]
unsafe fn dyn_open(p: *const c_char) -> *mut c_void {
    extern "C" { fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void; }
    dlopen(p, 2)
}
#[cfg(unix)]
unsafe fn dyn_sym(h: *mut c_void, s: *const c_char) -> *mut c_void {
    extern "C" { fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void; }
    dlsym(h, s)
}
#[cfg(windows)]
unsafe fn dyn_open(p: *const c_char) -> *mut c_void {
    extern "system" { fn LoadLibraryA(name: *const c_char) -> *mut c_void; }
    LoadLibraryA(p)
}
#[cfg(windows)]
unsafe fn dyn_sym(h: *mut c_void, s: *const c_char) -> *mut c_void {
    extern "system" { fn GetProcAddress(h: *mut c_void, sym: *const c_char) -> *mut c_void; }
    GetProcAddress(h, s)
}

const ORT_API_VERSION: u32 = 17;
const ORT_LOGGING_ERROR: i32 = 3;
const ORT_DEVICE_ALLOCATOR: i32 = 0;
const ORT_MEM_TYPE_DEFAULT: i32 = 0;
const ONNX_TENSOR_FLOAT: i32 = 1;
const ONNX_TENSOR_INT64: i32 = 7;

// Verified OrtApi v17..v20 vtable indices from official `onnxruntime_c_api.h` (slot 0 = CreateStatus):
const IDX_GET_ERROR_MESSAGE: usize = 2;
const IDX_CREATE_ENV: usize = 3;
const IDX_CREATE_SESSION: usize = 7;
const IDX_RUN: usize = 9;
const IDX_CREATE_SESSION_OPTIONS: usize = 10;
const IDX_DISABLE_CPU_MEM_ARENA: usize = 19;
const IDX_SET_INTRA_OP_THREADS: usize = 24;
const IDX_SESSION_GET_INPUT_COUNT: usize = 30;
const IDX_SESSION_GET_OUTPUT_COUNT: usize = 31;
const IDX_SESSION_GET_INPUT_NAME: usize = 36;
const IDX_SESSION_GET_OUTPUT_NAME: usize = 37;
const IDX_CREATE_TENSOR_WITH_DATA: usize = 49;
const IDX_GET_TENSOR_MUTABLE_DATA: usize = 51;
const IDX_GET_TENSOR_SHAPE_ELEM_COUNT: usize = 64;
const IDX_GET_TENSOR_TYPE_AND_SHAPE: usize = 65;
const IDX_CREATE_CPU_MEMORY_INFO: usize = 69;
const IDX_ALLOCATOR_FREE: usize = 76;
const IDX_GET_DEFAULT_ALLOCATOR: usize = 78;
const IDX_RELEASE_ENV: usize = 92;
const IDX_RELEASE_STATUS: usize = 93;
const IDX_RELEASE_MEMORY_INFO: usize = 94;
const IDX_RELEASE_SESSION: usize = 95;
const IDX_RELEASE_VALUE: usize = 96;
const IDX_RELEASE_TENSOR_INFO: usize = 99;
const IDX_RELEASE_SESSION_OPTIONS: usize = 100;

#[repr(C)]
struct OrtApiBase {
    get_api: extern "C" fn(version: u32) -> *const *const c_void,
    #[allow(dead_code)]
    get_version_string: extern "C" fn() -> *const c_char,
}

type OrtGetApiBaseFn = extern "C" fn() -> *const OrtApiBase;

struct OrtApi {
    vtable: *const *const c_void,
    _lib: *mut c_void,
}

unsafe impl Send for OrtApi {}
unsafe impl Sync for OrtApi {}

impl OrtApi {
    unsafe fn slot(&self, idx: usize) -> *const c_void {
        *self.vtable.add(idx)
    }

    fn load() -> Result<Self, String> {
        let mut cands = Vec::<PathBuf>::new();
        if let Ok(p) = std::env::var("K12_ORT_LIB") {
            if !p.trim().is_empty() {
                cands.push(PathBuf::from(p));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                cands.push(dir.join("lib/libonnxruntime.so"));
                cands.push(dir.join("lib/libonnxruntime.dylib"));
                cands.push(dir.join("lib/onnxruntime.dll"));
                cands.push(dir.join("onnxruntime.dll"));
                cands.push(dir.join("../lib/libonnxruntime.so"));
                cands.push(dir.join("../lib/libonnxruntime.dylib"));
            }
        }
        cands.push(PathBuf::from("/opt/k12-pure/lib/libonnxruntime.so"));
        cands.push(PathBuf::from("libonnxruntime.so"));
        cands.push(PathBuf::from("libonnxruntime.dylib"));
        cands.push(PathBuf::from("onnxruntime.dll"));
        let mut last_err = String::from("no_ort_lib_found");
        for p in cands {
            let s = p.to_string_lossy();
            let cstr = match CString::new(s.as_ref()) {
                Ok(c) => c,
                Err(_) => continue,
            };
            let handle = unsafe { dyn_open(cstr.as_ptr()) };
            if handle.is_null() {
                last_err = format!("dlopen_failed:{s}");
                continue;
            }
            let sym = CString::new("OrtGetApiBase").unwrap();
            let base_fn_ptr = unsafe { dyn_sym(handle, sym.as_ptr()) };
            if base_fn_ptr.is_null() {
                last_err = format!("missing_OrtGetApiBase:{s}");
                continue;
            }
            let get_base: OrtGetApiBaseFn = unsafe { std::mem::transmute(base_fn_ptr) };
            let base = get_base();
            if base.is_null() {
                last_err = format!("null_OrtApiBase:{s}");
                continue;
            }
            let vt = unsafe { ((*base).get_api)(ORT_API_VERSION) };
            if vt.is_null() {
                last_err = format!("unsupported_ort_api_v{ORT_API_VERSION}:{s}");
                continue;
            }
            return Ok(Self { vtable: vt, _lib: handle });
        }
        Err(last_err)
    }

    unsafe fn check(&self, status: *mut c_void, ctx: &str) -> Result<(), String> {
        if status.is_null() {
            return Ok(());
        }
        let get_msg: extern "C" fn(*const c_void) -> *const c_char = std::mem::transmute(self.slot(IDX_GET_ERROR_MESSAGE));
        let rel: extern "C" fn(*mut c_void) = std::mem::transmute(self.slot(IDX_RELEASE_STATUS));
        let msg = CStr::from_ptr(get_msg(status)).to_string_lossy().to_string();
        rel(status);
        Err(format!("ort_{ctx}:{msg}"))
    }

    unsafe fn create_env(&self, logid: &str) -> Result<*mut c_void, String> {
        let f: extern "C" fn(i32, *const c_char, *mut *mut c_void) -> *mut c_void = std::mem::transmute(self.slot(IDX_CREATE_ENV));
        let cid = CString::new(logid).unwrap();
        let mut out: *mut c_void = std::ptr::null_mut();
        self.check(f(ORT_LOGGING_ERROR, cid.as_ptr(), &mut out), "create_env")?;
        Ok(out)
    }

    unsafe fn create_session_opts(&self, threads: i32) -> Result<*mut c_void, String> {
        let f_new: extern "C" fn(*mut *mut c_void) -> *mut c_void = std::mem::transmute(self.slot(IDX_CREATE_SESSION_OPTIONS));
        let f_dis: extern "C" fn(*mut c_void) -> *mut c_void = std::mem::transmute(self.slot(IDX_DISABLE_CPU_MEM_ARENA));
        let f_thr: extern "C" fn(*mut c_void, i32) -> *mut c_void = std::mem::transmute(self.slot(IDX_SET_INTRA_OP_THREADS));
        let mut opts: *mut c_void = std::ptr::null_mut();
        self.check(f_new(&mut opts), "create_opts")?;
        self.check(f_dis(opts), "disable_arena")?;
        self.check(f_thr(opts, threads), "set_threads")?;
        Ok(opts)
    }

    unsafe fn release_session_opts(&self, opts: *mut c_void) {
        let f: extern "C" fn(*mut c_void) = std::mem::transmute(self.slot(IDX_RELEASE_SESSION_OPTIONS));
        if !opts.is_null() { f(opts); }
    }

    unsafe fn create_session(&self, env: *const c_void, path: &Path, opts: *const c_void) -> Result<*mut c_void, String> {
        let f: extern "C" fn(*const c_void, *const c_char, *const c_void, *mut *mut c_void) -> *mut c_void =
            std::mem::transmute(self.slot(IDX_CREATE_SESSION));
        let cp = CString::new(path.to_string_lossy().as_ref()).map_err(|_| "bad_model_path")?;
        let mut out: *mut c_void = std::ptr::null_mut();
        self.check(f(env, cp.as_ptr(), opts, &mut out), &format!("load:{}", path.display()))?;
        Ok(out)
    }

    unsafe fn release_session(&self, sess: *mut c_void) {
        let f: extern "C" fn(*mut c_void) = std::mem::transmute(self.slot(IDX_RELEASE_SESSION));
        if !sess.is_null() { f(sess); }
    }

    unsafe fn create_cpu_mem_info(&self) -> Result<*mut c_void, String> {
        let f: extern "C" fn(i32, i32, *mut *mut c_void) -> *mut c_void = std::mem::transmute(self.slot(IDX_CREATE_CPU_MEMORY_INFO));
        let mut out: *mut c_void = std::ptr::null_mut();
        self.check(f(ORT_DEVICE_ALLOCATOR, ORT_MEM_TYPE_DEFAULT, &mut out), "cpu_mem_info")?;
        Ok(out)
    }

    unsafe fn default_allocator(&self) -> Result<*mut c_void, String> {
        let f: extern "C" fn(*mut *mut c_void) -> *mut c_void = std::mem::transmute(self.slot(IDX_GET_DEFAULT_ALLOCATOR));
        let mut out: *mut c_void = std::ptr::null_mut();
        self.check(f(&mut out), "default_alloc")?;
        Ok(out)
    }

    unsafe fn session_io_names(&self, sess: *const c_void) -> Result<(Vec<String>, Vec<String>), String> {
        let f_ic: extern "C" fn(*const c_void, *mut usize) -> *mut c_void = std::mem::transmute(self.slot(IDX_SESSION_GET_INPUT_COUNT));
        let f_oc: extern "C" fn(*const c_void, *mut usize) -> *mut c_void = std::mem::transmute(self.slot(IDX_SESSION_GET_OUTPUT_COUNT));
        let f_in: extern "C" fn(*const c_void, usize, *mut c_void, *mut *mut c_char) -> *mut c_void = std::mem::transmute(self.slot(IDX_SESSION_GET_INPUT_NAME));
        let f_on: extern "C" fn(*const c_void, usize, *mut c_void, *mut *mut c_char) -> *mut c_void = std::mem::transmute(self.slot(IDX_SESSION_GET_OUTPUT_NAME));
        let f_free: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(self.slot(IDX_ALLOCATOR_FREE));
        let alloc = self.default_allocator()?;
        let (mut ni, mut no) = (0usize, 0usize);
        self.check(f_ic(sess, &mut ni), "in_count")?;
        self.check(f_oc(sess, &mut no), "out_count")?;
        let mut ins = Vec::with_capacity(ni);
        for i in 0..ni {
            let mut p: *mut c_char = std::ptr::null_mut();
            self.check(f_in(sess, i, alloc, &mut p), "in_name")?;
            ins.push(CStr::from_ptr(p).to_string_lossy().to_string());
            let _ = f_free(alloc, p as *mut c_void);
        }
        let mut outs = Vec::with_capacity(no);
        for i in 0..no {
            let mut p: *mut c_char = std::ptr::null_mut();
            self.check(f_on(sess, i, alloc, &mut p), "out_name")?;
            outs.push(CStr::from_ptr(p).to_string_lossy().to_string());
            let _ = f_free(alloc, p as *mut c_void);
        }
        Ok((ins, outs))
    }

    unsafe fn tensor_f32(&self, mem: *const c_void, data: &mut [f32], shape: &[i64]) -> Result<*mut c_void, String> {
        let f: extern "C" fn(*const c_void, *mut c_void, usize, *const i64, usize, i32, *mut *mut c_void) -> *mut c_void =
            std::mem::transmute(self.slot(IDX_CREATE_TENSOR_WITH_DATA));
        let mut out: *mut c_void = std::ptr::null_mut();
        self.check(f(mem, data.as_mut_ptr() as *mut c_void, std::mem::size_of_val(data), shape.as_ptr(), shape.len(), ONNX_TENSOR_FLOAT, &mut out), "tensor_f32")?;
        Ok(out)
    }

    unsafe fn tensor_i64(&self, mem: *const c_void, data: &mut [i64], shape: &[i64]) -> Result<*mut c_void, String> {
        let f: extern "C" fn(*const c_void, *mut c_void, usize, *const i64, usize, i32, *mut *mut c_void) -> *mut c_void =
            std::mem::transmute(self.slot(IDX_CREATE_TENSOR_WITH_DATA));
        let mut out: *mut c_void = std::ptr::null_mut();
        self.check(f(mem, data.as_mut_ptr() as *mut c_void, std::mem::size_of_val(data), shape.as_ptr(), shape.len(), ONNX_TENSOR_INT64, &mut out), "tensor_i64")?;
        Ok(out)
    }

    unsafe fn release_value(&self, v: *mut c_void) {
        let f: extern "C" fn(*mut c_void) = std::mem::transmute(self.slot(IDX_RELEASE_VALUE));
        if !v.is_null() { f(v); }
    }

    unsafe fn run(
        &self,
        sess: *mut c_void,
        in_names: &[*const c_char],
        inputs: &[*const c_void],
        out_names: &[*const c_char],
        outputs: &mut [*mut c_void],
    ) -> Result<(), String> {
        let f: extern "C" fn(*mut c_void, *const c_void, *const *const c_char, *const *const c_void, usize, *const *const c_char, usize, *mut *mut c_void) -> *mut c_void =
            std::mem::transmute(self.slot(IDX_RUN));
        self.check(f(sess, std::ptr::null(), in_names.as_ptr(), inputs.as_ptr(), inputs.len(), out_names.as_ptr(), out_names.len(), outputs.as_mut_ptr()), "run")
    }

    unsafe fn read_tensor_f32(&self, val: *mut c_void) -> Result<Vec<f32>, String> {
        let f_info: extern "C" fn(*const c_void, *mut *mut c_void) -> *mut c_void = std::mem::transmute(self.slot(IDX_GET_TENSOR_TYPE_AND_SHAPE));
        let f_cnt: extern "C" fn(*const c_void, *mut usize) -> *mut c_void = std::mem::transmute(self.slot(IDX_GET_TENSOR_SHAPE_ELEM_COUNT));
        let f_data: extern "C" fn(*mut c_void, *mut *mut c_void) -> *mut c_void = std::mem::transmute(self.slot(IDX_GET_TENSOR_MUTABLE_DATA));
        let f_rel: extern "C" fn(*mut c_void) = std::mem::transmute(self.slot(IDX_RELEASE_TENSOR_INFO));
        let mut info: *mut c_void = std::ptr::null_mut();
        self.check(f_info(val, &mut info), "get_info")?;
        let mut n = 0usize;
        let rc = f_cnt(info, &mut n);
        f_rel(info);
        self.check(rc, "get_elem_count")?;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        self.check(f_data(val, &mut ptr), "get_data")?;
        let slice = std::slice::from_raw_parts(ptr as *const f32, n);
        Ok(slice.to_vec())
    }
}

struct OrtRuntime {
    ort: OrtApi,
    env: *mut c_void,
    mem: *mut c_void,
    mdir: PathBuf,
}

impl OrtRuntime {
    fn open() -> Result<Self, String> {
        let mdir = models_dir()?;
        let ort = OrtApi::load()?;
        let (env, mem) = unsafe {
            let env = ort.create_env("k12_voice")?;
            let mem = ort.create_cpu_mem_info()?;
            (env, mem)
        };
        Ok(Self { ort, env, mem, mdir })
    }

    fn load_session(&self, filename: &str, threads: i32) -> Result<(*mut c_void, Vec<String>, Vec<String>), String> {
        unsafe {
            let opts = self.ort.create_session_opts(threads)?;
            let sess_res = self.ort.create_session(self.env, &self.mdir.join(filename), opts);
            self.ort.release_session_opts(opts);
            let sess = sess_res?;
            match self.ort.session_io_names(sess) {
                Ok((ins, outs)) => Ok((sess, ins, outs)),
                Err(e) => {
                    self.ort.release_session(sess);
                    Err(e)
                }
            }
        }
    }
}

impl Drop for OrtRuntime {
    fn drop(&mut self) {
        unsafe {
            let rel_m: extern "C" fn(*mut c_void) = std::mem::transmute(self.ort.slot(IDX_RELEASE_MEMORY_INFO));
            let rel_e: extern "C" fn(*mut c_void) = std::mem::transmute(self.ort.slot(IDX_RELEASE_ENV));
            if !self.mem.is_null() { rel_m(self.mem); }
            if !self.env.is_null() { rel_e(self.env); }
        }
    }
}

fn pick_name(xs: &[String], want: &str, fb: usize) -> CString {
    let s = xs
        .iter()
        .find(|s| s.as_str() == want)
        .cloned()
        .or_else(|| xs.get(fb).cloned())
        .unwrap_or_else(|| want.to_string());
    CString::new(s).unwrap()
}

fn models_dir() -> Result<PathBuf, String> {
    let mut cands = Vec::<PathBuf>::new();
    if let Ok(p) = std::env::var("K12_VOICE_MODELS_DIR") {
        if !p.trim().is_empty() { cands.push(PathBuf::from(p)); }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("models"));
            cands.push(d.join("../models"));
        }
    }
    cands.push(PathBuf::from("/opt/k12-pure/models"));
    cands.push(PathBuf::from("/Users/blackbird/.gemini/antigravity/scratch/k12_voice_models"));
    for d in cands {
        if d.join("kokoro-v1.0.int8.onnx").exists() && d.join("parakeet_ctc_110m_int8.onnx").exists() {
            return Ok(d);
        }
    }
    Err("voice_models_dir_not_found".into())
}

struct CtcCfg {
    blank_id: i64,
    subsampling: usize,
    vocab_size: usize,
}

fn load_ctc_cfg(fab: &mut GridFabric) -> Result<CtcCfg, String> {
    let GridVal::Map(m) = fab.call_grid("VC12", "ctc-cfg", &[])? else {
        return Err("bad_ctc_cfg".into());
    };
    let blank_id = m.get("blank_id").map(|v| v.as_i64()).unwrap_or(1024);
    let subsampling = m.get("subsampling").map(|v| v.as_i64().max(1) as usize).unwrap_or(8);
    let vocab_size = m.get("vocab_size").map(|v| v.as_i64().max(2) as usize).unwrap_or(1025);
    Ok(CtcCfg { blank_id, subsampling, vocab_size })
}

struct SynthPlan {
    tokens: Vec<i64>,
    blend: Vec<(String, f32)>,
    blend_val: GridVal,
    voice_label: String,
    pitch_ratio: f32,
    speed: f32,
}

fn parse_synth_plan(val: GridVal) -> Result<SynthPlan, String> {
    let GridVal::Map(m) = val else { return Err("bad_synth_plan".into()); };
    let ok = m.get("ok").map(|v| v.as_bool()).unwrap_or(false);
    let tokens: Vec<i64> = match m.get("tokens") {
        Some(GridVal::List(xs)) => xs.iter().map(|v| v.as_i64()).collect(),
        _ => Vec::new(),
    };
    let blend_val = m.get("blend").cloned().unwrap_or_else(|| GridVal::list(vec![]));
    let mut blend = Vec::new();
    if let GridVal::List(xs) = &blend_val {
        for item in xs.iter() {
            if let GridVal::Map(bm) = item {
                let voice = bm.get("voice").map(|v| v.as_str_owned()).unwrap_or_default();
                let weight = bm.get("weight").map(|v| v.as_f64() as f32).unwrap_or(0.0);
                if !voice.is_empty() && weight > 0.0 {
                    blend.push((voice, weight));
                }
            }
        }
    }
    let voice_label = m.get("voice_label").map(|v| v.as_str_owned()).unwrap_or_else(|| "k12-dna".into());
    let pitch_ratio = m.get("pitch_ratio").map(|v| v.as_f64() as f32).unwrap_or(1.0);
    let speed = m.get("speed").map(|v| v.as_f64() as f32).unwrap_or(1.0);
    if !ok || tokens.len() <= 2 {
        return Err("empty_phonemes".into());
    }
    if blend.is_empty() {
        return Err("empty_voice_blend".into());
    }
    Ok(SynthPlan { tokens, blend, blend_val, voice_label, pitch_ratio, speed })
}

pub fn fft512(re: &mut [f32; 512], im: &mut [f32; 512]) {
    // In-place 512-point Radix-2 Cooley-Tukey FFT.
    let mut j = 0usize;
    for i in 1..512usize {
        let mut bit = 256usize;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= 512 {
        let half = len >> 1;
        let ang = -2.0 * std::f32::consts::PI / (len as f32);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0usize;
        while i < 512 {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in 0..half {
                let u = i + k;
                let v = u + half;
                let vr = re[v] * wr - im[v] * wi;
                let vi = re[v] * wi + im[v] * wr;
                re[v] = re[u] - vr;
                im[v] = im[u] - vi;
                re[u] += vr;
                im[u] += vi;
                let nwr = wr * wlen_re - wi * wlen_im;
                wi = wr * wlen_im + wi * wlen_re;
                wr = nwr;
            }
            i += len;
        }
        len <<= 1;
    }
}

fn build_nemo80_mel_fb() -> Vec<f32> {
    // Exact Slaney 80-mel filterbank matching `onnx-asr/preprocessors/fbanks.py` (n_fft=512, n_freqs=257, sr=16000)
    const N_MELS: usize = 80;
    const N_FREQS: usize = 257;
    let hz_to_mel = |f: f64| -> f64 {
        if f < 1000.0 {
            3.0 * f / 200.0
        } else {
            15.0 + 27.0 * (f / 1000.0 + (f32::EPSILON as f64)).ln() / 6.4f64.ln()
        }
    };
    let mel_to_hz = |m: f64| -> f64 {
        if m < 15.0 {
            200.0 * m / 3.0
        } else {
            1000.0 * 6.4f64.powf((m - 15.0) / 27.0)
        }
    };
    let m_min = hz_to_mel(0.0);
    let m_max = hz_to_mel(8000.0);
    let mut f_pts = [0.0f64; N_MELS + 2];
    for i in 0..(N_MELS + 2) {
        f_pts[i] = mel_to_hz(m_min + (m_max - m_min) * (i as f64) / ((N_MELS + 1) as f64));
    }
    let mut fb = vec![0.0f32; N_MELS * N_FREQS];
    for m in 0..N_MELS {
        let f_lo = f_pts[m];
        let f_c = f_pts[m + 1];
        let f_hi = f_pts[m + 2];
        let enorm = 2.0 / (f_hi - f_lo);
        for k in 0..N_FREQS {
            let freq = (k as f64) * 8000.0 / ((N_FREQS - 1) as f64);
            let up = (freq - f_lo) / (f_c - f_lo);
            let dn = (f_hi - freq) / (f_hi - f_c);
            fb[m * N_FREQS + k] = (up.min(dn).max(0.0) * enorm) as f32;
        }
    }
    fb
}

pub fn compute_nemo80_mel(pcm: &[f32]) -> (Vec<f32>, usize, usize) {
    // Exact NeMo-80 LogMelSpectrogram matching `onnx-asr/preprocessors/nemo.py`:
    // preemph=0.97, pad=[256,256], symmetric hann(400) centered in 512, hop=160, ln(mel + 2^-24), per-bin norm.
    const N_FFT: usize = 512;
    const WIN_LEN: usize = 400;
    const WIN_PAD: usize = (N_FFT - WIN_LEN) / 2; // 56
    const HOP: usize = 160;
    const N_MELS: usize = 80;
    const N_FREQS: usize = 257;
    const PREEMPH: f32 = 0.97;
    let log_guard = 2.0f32.powi(-24);

    let n = pcm.len();
    if n < HOP {
        return (vec![0.0f32; N_MELS], 1, 1);
    }
    let frames = n / HOP + 1;
    let feat_len = (n / HOP).max(1).min(frames);

    // Preemphasis + [256, 256] zero padding
    let mut padded = vec![0.0f32; n + N_FFT];
    padded[256] = pcm[0];
    for i in 1..n {
        padded[256 + i] = pcm[i] - PREEMPH * pcm[i - 1];
    }

    // Symmetric Hann window centered inside 512
    let mut win = [0.0f32; N_FFT];
    for i in 0..WIN_LEN {
        win[WIN_PAD + i] = 0.5 * (1.0 - (2.0 * std::f64::consts::PI * (i as f64) / ((WIN_LEN - 1) as f64)).cos()) as f32;
    }

    let fb = build_nemo80_mel_fb();
    let mut feat = vec![0.0f32; N_MELS * frames];
    let mut re = [0.0f32; N_FFT];
    let mut im = [0.0f32; N_FFT];
    let mut pwr = [0.0f32; N_FREQS];

    for t in 0..frames {
        let off = t * HOP;
        for i in 0..N_FFT {
            re[i] = padded[off + i] * win[i];
            im[i] = 0.0;
        }
        fft512(&mut re, &mut im);
        for k in 0..N_FREQS {
            pwr[k] = re[k] * re[k] + im[k] * im[k];
        }
        for m in 0..N_MELS {
            let fbase = m * N_FREQS;
            let mut sum = 0.0f32;
            for k in 0..N_FREQS {
                sum += fb[fbase + k] * pwr[k];
            }
            feat[m * frames + t] = (sum + log_guard).ln();
        }
    }

    // Per-mel-bin normalization over 0..feat_len (var denominator = feat_len - 1)
    let denom = (feat_len.saturating_sub(1).max(1)) as f32;
    let flf = feat_len as f32;
    for m in 0..N_MELS {
        let row = &mut feat[m * frames..(m + 1) * frames];
        let mut mean = 0.0f32;
        for t in 0..feat_len {
            mean += row[t];
        }
        mean /= flf;
        let mut var = 0.0f32;
        for t in 0..feat_len {
            let d = row[t] - mean;
            var += d * d;
        }
        var /= denom;
        let inv_std = 1.0 / (var.sqrt() + 1e-5);
        for t in 0..feat_len {
            row[t] = (row[t] - mean) * inv_std;
        }
        for t in feat_len..frames {
            row[t] = 0.0;
        }
    }
    (feat, frames, feat_len)
}

fn read_u16_le(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn read_u32_le(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

pub fn parse_npy_f32(data: &[u8]) -> Result<Vec<f32>, String> {
    if data.len() < 12 || &data[0..6] != b"\x93NUMPY" {
        return Err("bad_npy_magic".into());
    }
    let maj = data[6];
    let (hdr_len, hdr_off) = if maj == 1 {
        (read_u16_le(data, 8) as usize, 10usize)
    } else {
        (read_u32_le(data, 8) as usize, 12usize)
    };
    let start = hdr_off + hdr_len;
    if start > data.len() {
        return Err("truncated_npy_header".into());
    }
    let hdr = String::from_utf8_lossy(&data[hdr_off..start]);
    if !hdr.contains("<f4") && !hdr.contains("'f4'") && !hdr.contains("float32") {
        return Err(format!("unsupported_npy_dtype:{hdr}"));
    }
    let raw = &data[start..];
    let count = raw.len() / 4;
    let mut out = Vec::with_capacity(count);
    for ch in raw.chunks_exact(4) {
        out.push(f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]));
    }
    Ok(out)
}

pub fn load_voices_from_zip(zip_bytes: &[u8], wanted: &[String]) -> Result<BTreeMap<String, Vec<f32>>, String> {
    // Generic uncompressed-ZIP EOCD -> Central Directory loader. Loads only requested stems (or all if empty).
    if zip_bytes.len() < 22 { return Err("short_zip".into()); }
    let search_lo = zip_bytes.len().saturating_sub(65_557);
    let mut eocd = None;
    for i in (search_lo..=zip_bytes.len() - 22).rev() {
        if &zip_bytes[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
    }
    let eocd_off = eocd.ok_or("no_zip_eocd")?;
    let total_entries = read_u16_le(zip_bytes, eocd_off + 10) as usize;
    let cd_off = read_u32_le(zip_bytes, eocd_off + 16) as usize;
    let mut out = BTreeMap::new();
    let mut pos = cd_off;
    for _ in 0..total_entries {
        if pos + 46 > zip_bytes.len() || &zip_bytes[pos..pos + 4] != b"PK\x01\x02" {
            break;
        }
        let method = read_u16_le(zip_bytes, pos + 10);
        let uncomp_sz = read_u32_le(zip_bytes, pos + 24) as usize;
        let name_len = read_u16_le(zip_bytes, pos + 28) as usize;
        let extra_len = read_u16_le(zip_bytes, pos + 30) as usize;
        let comm_len = read_u16_le(zip_bytes, pos + 32) as usize;
        let lfh_off = read_u32_le(zip_bytes, pos + 42) as usize;
        if pos + 46 + name_len + extra_len + comm_len > zip_bytes.len() { break; }
        let name = String::from_utf8_lossy(&zip_bytes[pos + 46..pos + 46 + name_len]).to_string();
        pos += 46 + name_len + extra_len + comm_len;
        if method != 0 || !name.ends_with(".npy") { continue; }
        let stem = name.trim_end_matches(".npy").to_string();
        if !wanted.is_empty() && !wanted.iter().any(|w| w == &stem) {
            continue;
        }
        if lfh_off + 30 > zip_bytes.len() || &zip_bytes[lfh_off..lfh_off + 4] != b"PK\x03\x04" { continue; }
        let ln_len = read_u16_le(zip_bytes, lfh_off + 26) as usize;
        let ex_len = read_u16_le(zip_bytes, lfh_off + 28) as usize;
        let data_off = lfh_off + 30 + ln_len + ex_len;
        if data_off + uncomp_sz > zip_bytes.len() { continue; }
        if let Ok(vec) = parse_npy_f32(&zip_bytes[data_off..data_off + uncomp_sz]) {
            if vec.len() >= 256 {
                out.insert(stem, vec);
            }
        }
    }
    if out.is_empty() { return Err("no_voices_loaded".into()); }
    Ok(out)
}

struct LoadedParakeet {
    sess: *mut c_void,
    in_sig: CString,
    has_len: bool,
    in_len: CString,
    out_lp: CString,
}

struct LoadedKokoro {
    sess: *mut c_void,
    in_tok: CString,
    in_sty: CString,
    in_spd: CString,
    out_aud: CString,
}

pub struct WarmVoiceEngine {
    rt: OrtRuntime,
    parakeet: Option<LoadedParakeet>,
    kokoro: Option<LoadedKokoro>,
    voices_cache: BTreeMap<String, Vec<f32>>,
}

impl WarmVoiceEngine {
    pub fn open() -> Result<Self, String> {
        Ok(Self {
            rt: OrtRuntime::open()?,
            parakeet: None,
            kokoro: None,
            voices_cache: BTreeMap::new(),
        })
    }

    fn ensure_parakeet(&mut self) -> Result<&LoadedParakeet, String> {
        if self.parakeet.is_none() {
            let (sess, in_names, out_names) = self.rt.load_session("parakeet_ctc_110m_int8.onnx", 4)?;
            let in_sig = pick_name(&in_names, "audio_signal", 0);
            let has_len = in_names.iter().any(|s| s == "length");
            let in_len = CString::new("length").unwrap();
            let out_lp = pick_name(&out_names, "logprobs", 0);
            self.parakeet = Some(LoadedParakeet { sess, in_sig, has_len, in_len, out_lp });
        }
        Ok(self.parakeet.as_ref().unwrap())
    }

    fn ensure_kokoro(&mut self) -> Result<&LoadedKokoro, String> {
        if self.kokoro.is_none() {
            let (sess, k_in, k_out) = self.rt.load_session("kokoro-v1.0.int8.onnx", 4)?;
            let in_tok = pick_name(&k_in, "tokens", 0);
            let in_sty = pick_name(&k_in, "style", 1);
            let in_spd = pick_name(&k_in, "speed", 2);
            let out_aud = pick_name(&k_out, "audio", 0);
            self.kokoro = Some(LoadedKokoro { sess, in_tok, in_sty, in_spd, out_aud });
        }
        Ok(self.kokoro.as_ref().unwrap())
    }

    fn ensure_voices(&mut self, wanted: &[String]) -> Result<(), String> {
        let missing: Vec<String> = wanted
            .iter()
            .filter(|w| !self.voices_cache.contains_key(w.as_str()))
            .cloned()
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        let zip_bytes = fs::read(self.rt.mdir.join("voices-v1.0.bin")).map_err(|e| format!("read_voices:{e}"))?;
        let loaded = load_voices_from_zip(&zip_bytes, &missing)?;
        for (k, v) in loaded {
            self.voices_cache.insert(k, v);
        }
        Ok(())
    }
}

impl Drop for WarmVoiceEngine {
    fn drop(&mut self) {
        unsafe {
            if let Some(p) = self.parakeet.take() {
                self.rt.ort.release_session(p.sess);
            }
            if let Some(k) = self.kokoro.take() {
                self.rt.ort.release_session(k.sess);
            }
        }
    }
}

fn transcribe_parakeet_ctc(warm: &mut WarmVoiceEngine, pcm: &[f32], fab: &mut GridFabric, ctx_text: &str) -> Result<(String, String), String> {
    let cfg = load_ctc_cfg(fab)?;
    let (mut feat, frames, feat_len) = compute_nemo80_mel(pcm);
    let _ = warm.ensure_parakeet()?;
    let pk = warm.parakeet.as_ref().unwrap();
    let mut len_arr = [feat_len as i64];

    let logprobs = unsafe {
        let t_sig = warm.rt.ort.tensor_f32(warm.rt.mem, &mut feat, &[1, 80, frames as i64])?;
        let t_len = if pk.has_len {
            Some(warm.rt.ort.tensor_i64(warm.rt.mem, &mut len_arr, &[1])?)
        } else {
            None
        };
        let mut out_v: [*mut c_void; 1] = [std::ptr::null_mut()];
        let rc = if let Some(tl) = t_len {
            warm.rt.ort.run(
                pk.sess,
                &[pk.in_sig.as_ptr(), pk.in_len.as_ptr()],
                &[t_sig, tl],
                &[pk.out_lp.as_ptr()],
                &mut out_v,
            )
        } else {
            warm.rt.ort.run(
                pk.sess,
                &[pk.in_sig.as_ptr()],
                &[t_sig],
                &[pk.out_lp.as_ptr()],
                &mut out_v,
            )
        };
        warm.rt.ort.release_value(t_sig);
        if let Some(tl) = t_len { warm.rt.ort.release_value(tl); }
        rc?;
        let lp = warm.rt.ort.read_tensor_f32(out_v[0]);
        warm.rt.ort.release_value(out_v[0]);
        lp?
    };
    let v = cfg.vocab_size;
    let t_out = logprobs.len() / v;
    if t_out == 0 {
        return Ok((String::new(), String::new()));
    }
    let valid_t = ((feat_len.saturating_sub(1)) / cfg.subsampling + 1).min(t_out);
    let mut raw_ids = Vec::with_capacity(valid_t);
    for t in 0..valid_t {
        let row = &logprobs[t * v..(t + 1) * v];
        let mut best_id = cfg.blank_id;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &val) in row.iter().enumerate() {
            if val > best_val {
                best_val = val;
                best_id = i as i64;
            }
        }
        raw_ids.push(GridVal::Int(best_id));
    }

    let decoded = fab.call_grid("VC12", "decode-and-ground", &[GridVal::list(raw_ids), GridVal::Str(ctx_text.to_string())])?;
    if let GridVal::Map(m) = decoded {
        let text = m.get("text").map(|x| x.as_str_owned()).unwrap_or_default();
        let raw_text = m.get("raw_text").map(|x| x.as_str_owned()).unwrap_or_else(|| text.clone());
        Ok((text, raw_text))
    } else {
        let s = decoded.as_str_owned();
        Ok((s.clone(), s))
    }
}

pub struct SpeakerDna {
    pub f0_hz: f32,
    pub brightness: f32,
    pub rms: f32,
    pub bands: [f32; 12],
}

fn goertzel_power(seg: &[f32], freq_hz: f32, sr: f32) -> f32 {
    let w = 2.0 * std::f32::consts::PI * freq_hz / sr;
    let coeff = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for &x in seg {
        let s0 = x + coeff * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0)
}

pub fn extract_speaker_dna(pcm: &[f32], sr: u32) -> SpeakerDna {
    if pcm.is_empty() || sr == 0 {
        return SpeakerDna { f0_hz: 150.0, brightness: 0.5, rms: 0.0, bands: [0.0; 12] };
    }
    let srf = sr as f32;
    let frame = (sr as usize * 40) / 1000;
    let hop = (sr as usize * 20) / 1000;
    let min_lag = (srf / 320.0) as usize;
    let max_lag = (srf / 80.0) as usize;
    let mut f0s = Vec::<f32>::new();
    let mut hi_sum = 0.0f32;
    let mut lo_sum = 0.0f32;
    let mut rms_acc = 0.0f32;
    let mut rms_n = 0usize;
    let mut bands = [0.0f32; 12];
    let band_freqs = [110.0f32, 180.0, 260.0, 380.0, 520.0, 740.0, 1050.0, 1500.0, 2100.0, 3000.0, 4200.0, 5800.0];
    let mut i = 0usize;
    while i + frame <= pcm.len() {
        let seg = &pcm[i..i + frame];
        let mean = seg.iter().copied().sum::<f32>() / (frame as f32);
        let rms = (seg.iter().map(|&x| (x - mean) * (x - mean)).sum::<f32>() / (frame as f32)).sqrt();
        rms_acc += rms;
        rms_n += 1;
        if rms >= 0.025 && max_lag < frame {
            let e0: f32 = seg.iter().map(|&x| (x - mean) * (x - mean)).sum();
            if e0 > 1e-6 {
                let (mut best_lag, mut best_c) = (min_lag, f32::NEG_INFINITY);
                for lag in min_lag..max_lag {
                    let mut c = 0.0f32;
                    for j in 0..(frame - lag) {
                        c += (seg[j] - mean) * (seg[j + lag] - mean);
                    }
                    if c > best_c {
                        best_c = c;
                        best_lag = lag;
                    }
                }
                if best_c / e0 > 0.35 && best_lag > 0 {
                    f0s.push(srf / (best_lag as f32));
                }
            }
            for (bi, &bf) in band_freqs.iter().enumerate() {
                let p = goertzel_power(seg, bf, srf);
                bands[bi] += p;
                if bf >= 1500.0 { hi_sum += p; } else if bf <= 800.0 { lo_sum += p; }
            }
        }
        i += hop.max(1);
    }
    let f0_hz = if f0s.is_empty() {
        150.0
    } else {
        f0s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        f0s[f0s.len() / 2]
    };
    let brightness = (hi_sum / (lo_sum + hi_sum + 1e-6)).clamp(0.0, 1.0);
    let bmax = bands.iter().copied().fold(1e-6f32, f32::max);
    for b in &mut bands { *b = (*b / bmax).sqrt(); }
    SpeakerDna { f0_hz, brightness, rms: if rms_n > 0 { rms_acc / rms_n as f32 } else { 0.0 }, bands }
}

fn text_to_ipa_espeak(text: &str) -> Option<String> {
    let bins = ["espeak-ng", "/opt/homebrew/bin/espeak-ng", "/usr/bin/espeak-ng"];
    for bin in bins {
        if let Ok(out) = Command::new(bin)
            .args(["-v", "en-us", "--ipa", "-q", "--", text])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() { return Some(s); }
            }
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct PersonaVoiceOverride {
    pub blend: Vec<(String, f32)>,
    pub blend_val: GridVal,
    pub voice_label: String,
    pub speed: f32,
    pub pitch_ratio: f32,
    pub pause_ms: u32,
    pub f0_hz: Option<f32>,
    pub brightness: Option<f32>,
}

pub fn pause_samples_16k(pause_ms: u32) -> usize {
    ((16_000u64 * pause_ms.min(2000) as u64) / 1000) as usize
}

pub fn split_sentences_for_cadence(text: &str) -> Vec<String> {
    let t = text.trim();
    if t.is_empty() { return Vec::new(); }
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = t.chars().collect();
    for i in 0..chars.len() {
        let ch = chars[i];
        cur.push(ch);
        let is_end = ch == '.' || ch == '?' || ch == '!';
        let next_ws = chars.get(i + 1).map(|c| c.is_whitespace()).unwrap_or(false);
        if is_end && next_ws {
            let s = cur.trim().to_string();
            if !s.is_empty() { out.push(s); }
            cur.clear();
        }
    }
    let tail = cur.trim().to_string();
    if !tail.is_empty() { out.push(tail); }
    if out.is_empty() { vec![t.to_string()] } else { out }
}

pub fn parse_persona_override(val: &GridVal) -> Option<PersonaVoiceOverride> {
    let GridVal::Map(m) = val else { return None; };
    let blend_val = m.get("blend")?.clone();
    let mut blend = Vec::new();
    if let GridVal::List(xs) = &blend_val {
        for item in xs.iter() {
            if let GridVal::Map(bm) = item {
                let voice = bm.get("voice").map(|v| v.as_str_owned()).unwrap_or_default();
                let weight = bm.get("weight").map(|v| v.as_f64() as f32).unwrap_or(0.0);
                if !voice.is_empty() && weight > 0.0 {
                    blend.push((voice, weight));
                }
            }
        }
    }
    if blend.is_empty() { return None; }
    let voice_label = m.get("voice_label").map(|v| v.as_str_owned()).unwrap_or_else(|| "persona12".into());
    let speed = m.get("speed").map(|v| v.as_f64() as f32).unwrap_or(1.0).clamp(0.75, 1.35);
    let pitch_ratio = m.get("pitch_ratio").map(|v| v.as_f64() as f32).unwrap_or(1.0).clamp(0.85, 1.15);
    let pause_ms = m.get("pause_ms").map(|v| v.as_i64().max(0).min(2000) as u32).unwrap_or(110);
    let f0_hz = m.get("f0_hz").map(|v| v.as_f64() as f32);
    let brightness = m.get("brightness").map(|v| v.as_f64() as f32);
    Some(PersonaVoiceOverride { blend, blend_val, voice_label, speed, pitch_ratio, pause_ms, f0_hz, brightness })
}

fn synthesize_kokoro_chunks(
    warm: &mut WarmVoiceEngine,
    fab: &mut GridFabric,
    chunks: &[String],
    dna: &SpeakerDna,
    has_ref: bool,
    override_vo: Option<&PersonaVoiceOverride>,
) -> Result<(Vec<f32>, String, GridVal, f32, usize), String> {
    let mut plans = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let trimmed = chunk.trim();
        if trimmed.is_empty() { continue; }
        let ipa = match text_to_ipa_espeak(trimmed) {
            Some(s) => s,
            None => fab.call_grid("VC12", "fallback-ipa", &[GridVal::Str(trimmed.to_string())])?.as_str_owned(),
        };
        let plan_val = fab.call_grid(
            "VC12",
            "prepare-synth",
            &[
                GridVal::Str(trimmed.to_string()),
                GridVal::Str(ipa),
                GridVal::Float(dna.f0_hz as f64),
                GridVal::Float(dna.brightness as f64),
                GridVal::Bool(has_ref),
            ],
        )?;
        if let Ok(mut p) = parse_synth_plan(plan_val) {
            if let Some(ov) = override_vo {
                p.blend = ov.blend.clone();
                p.blend_val = ov.blend_val.clone();
                p.voice_label = ov.voice_label.clone();
                p.speed = ov.speed;
                p.pitch_ratio = ov.pitch_ratio;
            }
            plans.push(p);
        }
    }
    if plans.is_empty() {
        return Err("empty_phonemes".into());
    }

    let wanted: Vec<String> = plans[0].blend.iter().map(|(n, _)| n.clone()).collect();
    warm.ensure_voices(&wanted)?;
    let _ = warm.ensure_kokoro()?;
    let kk = warm.kokoro.as_ref().unwrap();

    let voice_label = plans[0].voice_label.clone();
    let blend_val = plans[0].blend_val.clone();
    let eff_ratio = if (plans[0].pitch_ratio - 1.0).abs() > 0.03 { plans[0].pitch_ratio } else { 1.0 };
    let mut all_16k = Vec::<f32>::new();
    let mut synth_err: Option<String> = None;

    let pause_n = pause_samples_16k(override_vo.map(|o| o.pause_ms).unwrap_or(110));
    for (ci, plan) in plans.iter().enumerate() {
        let tok_len = plan.tokens.len().saturating_sub(2).min(509);
        let mut style = vec![0.0f32; 256];
        let mut wsum = 0.0f32;
        for (name, w) in &plan.blend {
            if let Some(v) = warm.voices_cache.get(name) {
                let max_row = (v.len() / 256).saturating_sub(1);
                let row = tok_len.min(max_row);
                let base = row * 256;
                for d in 0..256 {
                    style[d] += w * v[base + d];
                }
                wsum += *w;
            }
        }
        if wsum <= 1e-6 {
            synth_err = Some("no_matching_voice_vectors".into());
            break;
        }
        if (wsum - 1.0).abs() > 1e-4 {
            for s in &mut style { *s /= wsum; }
        }
        let mut tokens = plan.tokens.clone();
        let mut speed = [plan.speed];
        let chunk_res = unsafe {
            let t_n = tokens.len() as i64;
            let t_tok = match warm.rt.ort.tensor_i64(warm.rt.mem, &mut tokens, &[1, t_n]) {
                Ok(x) => x,
                Err(e) => { synth_err = Some(e); break; }
            };
            let t_sty = match warm.rt.ort.tensor_f32(warm.rt.mem, &mut style, &[1, 256]) {
                Ok(x) => x,
                Err(e) => { warm.rt.ort.release_value(t_tok); synth_err = Some(e); break; }
            };
            let t_spd = match warm.rt.ort.tensor_f32(warm.rt.mem, &mut speed, &[1]) {
                Ok(x) => x,
                Err(e) => { warm.rt.ort.release_value(t_tok); warm.rt.ort.release_value(t_sty); synth_err = Some(e); break; }
            };
            let mut out_v: [*mut c_void; 1] = [std::ptr::null_mut()];
            let rc = warm.rt.ort.run(
                kk.sess,
                &[kk.in_tok.as_ptr(), kk.in_sty.as_ptr(), kk.in_spd.as_ptr()],
                &[t_tok, t_sty, t_spd],
                &[kk.out_aud.as_ptr()],
                &mut out_v,
            );
            warm.rt.ort.release_value(t_tok);
            warm.rt.ort.release_value(t_sty);
            warm.rt.ort.release_value(t_spd);
            match rc {
                Ok(()) => {
                    let aud = warm.rt.ort.read_tensor_f32(out_v[0]);
                    warm.rt.ort.release_value(out_v[0]);
                    aud
                }
                Err(e) => Err(e),
            }
        };
        match chunk_res {
            Ok(audio_24k) if !audio_24k.is_empty() => {
                if ci > 0 && pause_n > 0 {
                    all_16k.extend(std::iter::repeat(0.0f32).take(pause_n));
                }
                let step = (24_000.0 / 16_000.0) * eff_ratio;
                let out_len = (((audio_24k.len() as f32) - 1.0) / step).max(1.0) as usize;
                all_16k.reserve(out_len);
                for i in 0..out_len {
                    let pos = (i as f32) * step;
                    let idx = pos as usize;
                    if idx + 1 >= audio_24k.len() { break; }
                    let frac = pos - (idx as f32);
                    all_16k.push(audio_24k[idx] * (1.0 - frac) + audio_24k[idx + 1] * frac);
                }
            }
            Ok(_) => {}
            Err(e) => { synth_err = Some(e); break; }
        }
    }

    if let Some(e) = synth_err {
        return Err(e);
    }
    if all_16k.is_empty() {
        return Err("empty_kokoro_audio".into());
    }
    Ok((all_16k, voice_label, blend_val, (eff_ratio * 1000.0).round() / 1000.0, plans.len()))
}

pub fn encode_wav_pcm16(samples: &[f32], sr: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sr.to_le_bytes());
    wav.extend_from_slice(&(sr * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        wav.extend_from_slice(&v.to_le_bytes());
    }
    wav
}

fn find_ffmpeg() -> &'static str {
    if Path::new("/opt/homebrew/bin/ffmpeg").exists() {
        "/opt/homebrew/bin/ffmpeg"
    } else if Path::new("/usr/bin/ffmpeg").exists() {
        "/usr/bin/ffmpeg"
    } else {
        "ffmpeg"
    }
}

fn bytes_to_pcm16k(buf: &[u8]) -> Option<Vec<f32>> {
    if buf.len() < 4000 { return None; }
    let mut pcm = Vec::with_capacity(buf.len() / 2);
    for ch in buf.chunks_exact(2) {
        pcm.push(i16::from_le_bytes([ch[0], ch[1]]) as f32 / 32768.0);
    }
    Some(pcm)
}

fn decode_media_pcm16k(url: &str) -> Option<(Vec<f32>, &'static str)> {
    let u = url.trim();
    if u.is_empty() || !crate::host::is_safe_public_url(u) {
        return None;
    }
    let is_meta_cdn = false;
    // Primary: direct ffmpeg with reconnect & 90s full-clip cap
    let ff = find_ffmpeg();
    let mut ff_cmd = Command::new(ff);
    ff_cmd.args([
        "-nostdin", "-loglevel", "error",
        "-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_delay_max", "2",
        "-rw_timeout", "15000000",
        "-user_agent", "Mozilla/5.0",
    ]);
    if is_meta_cdn {
        ff_cmd.args(["-headers", "Referer: https://www.instagram.com/\r\n"]);
    }
    if let Ok(mut child) = ff_cmd
        .args(["-protocol_whitelist", "http,https,tcp,tls,crypto", "-i", u, "-t", "90", "-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut out) = child.stdout.take() {
            let mut buf = Vec::with_capacity(1_200_000);
            let _ = out.by_ref().take(3_200_000).read_to_end(&mut buf);
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                if let Some(pcm) = bytes_to_pcm16k(&buf) {
                    return Some((pcm, "direct_ffmpeg"));
                }
            }
        }
    }
    // Fallback: curl -4 piped into ffmpeg (bypasses IPv6 CDN DNS/TLS quirks)
    let mut curl_cmd = Command::new("curl");
    curl_cmd.args([
        "-4", "-fsSL", "--max-time", "25", "--max-filesize", "41943040",
        "--proto", "=http,https", "--proto-redir", "=http,https",
        "-A", "Mozilla/5.0",
    ]);
    if is_meta_cdn {
        curl_cmd.args(["-H", "Referer: https://www.instagram.com/"]);
    }
    let mut curl_child = curl_cmd
        .args(["--", u])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let curl_out = curl_child.stdout.take()?;
    let mut ff_child = Command::new(ff)
        .args(["-nostdin", "-loglevel", "error", "-i", "pipe:0", "-t", "90", "-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1"])
        .stdin(Stdio::from(curl_out))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut buf = Vec::with_capacity(1_200_000);
    if let Some(mut out) = ff_child.stdout.take() {
        let _ = out.by_ref().take(3_200_000).read_to_end(&mut buf);
    }
    let ff_ok = ff_child.wait().map(|s| s.success()).unwrap_or(false);
    let _ = curl_child.kill();
    let _ = curl_child.wait();
    if ff_ok {
        bytes_to_pcm16k(&buf).map(|p| (p, "curl4_ffmpeg"))
    } else {
        None
    }
}

pub fn decode_wav_pcm16k_file(path: &Path) -> Result<Vec<f32>, String> {
    let raw = fs::read(path).map_err(|e| format!("read_wav:{e}"))?;
    if raw.len() < 44 || &raw[0..4] != b"RIFF" {
        return Err("invalid_wav".into());
    }
    let mut pos = 12usize;
    while pos + 8 <= raw.len() {
        let id = &raw[pos..pos + 4];
        let sz = read_u32_le(&raw, pos + 4) as usize;
        pos += 8;
        if id == b"data" {
            let end = (pos + sz).min(raw.len());
            let mut pcm = Vec::with_capacity((end - pos) / 2);
            for ch in raw[pos..end].chunks_exact(2) {
                pcm.push(i16::from_le_bytes([ch[0], ch[1]]) as f32 / 32768.0);
            }
            return Ok(pcm);
        }
        pos += sz + (sz & 1);
    }
    Err("no_wav_data_chunk".into())
}

pub fn transcribe_wav_file(path: &Path, fab: &mut GridFabric) -> Result<String, String> {
    let pcm = decode_wav_pcm16k_file(path)?;
    let mut warm = WarmVoiceEngine::open()?;
    let (txt, _) = transcribe_parakeet_ctc(&mut warm, &pcm, fab, "")?;
    Ok(txt)
}

fn grids_val() -> GridVal {
    GridVal::list(vec![
        GridVal::Str("VC12".into()),
        GridVal::Str("VC12_CTC".into()),
        GridVal::Str("VC12_LEX".into()),
        GridVal::Str("VC12_PHON".into()),
        GridVal::Str("VC12_DNA".into()),
        GridVal::Str("AS12".into()),
    ])
}

fn err_json(msg: &str) -> String {
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(false));
    m.insert("engine".into(), GridVal::Str("k12-pure-rust-ort".into()));
    m.insert("asr_engine".into(), GridVal::Str("parakeet-ctc-110m+vc12_ctc".into()));
    m.insert("zero_python".into(), GridVal::Bool(true));
    m.insert("zero_whisper".into(), GridVal::Bool(true));
    m.insert("grids".into(), grids_val());
    m.insert("error".into(), GridVal::Str(msg.to_string()));
    GridVal::map(m).to_json()
}

pub fn clone_voice_warm(body_json: &str, fab: &mut GridFabric, warm: &mut WarmVoiceEngine) -> (bool, String) {
    let t0 = Instant::now();
    let parsed = match json_parse(body_json) {
        Ok(GridVal::Map(m)) => m,
        _ => return (false, err_json("bad_json")),
    };
    let get_s = |k: &str| parsed.get(k).map(|v| v.as_str_owned()).unwrap_or_default();
    let mode = get_s("mode");

    if mode == "synth" {
        let txt = get_s("text");
        if txt.trim().is_empty() {
            return (true, err_json("empty_chunk_text"));
        }
        let persona_id = get_s("persona");
        let mut ov_opt: Option<PersonaVoiceOverride> = if !persona_id.trim().is_empty() {
            fab.call_grid("PERSONA12", "voice-blend", &[GridVal::Str(persona_id.trim().to_string())])
                .ok()
                .and_then(|v| parse_persona_override(&v))
        } else {
            None
        };
        if ov_opt.is_none() && parsed.get("blend").is_some() {
            ov_opt = parse_persona_override(&GridVal::map((*parsed).clone()));
        }
        if let Some(ref mut ov) = ov_opt {
            if let Some(sp) = parsed.get("speed") { ov.speed = (sp.as_f64() as f32).clamp(0.75, 1.35); }
            if let Some(pm) = parsed.get("pause_ms") { ov.pause_ms = pm.as_i64().max(0).min(2000) as u32; }
        }
        let f0_hz = parsed.get("f0_hz").map(|v| v.as_f64() as f32).or_else(|| ov_opt.as_ref().and_then(|o| o.f0_hz)).unwrap_or(140.0);
        let brightness = parsed.get("brightness").map(|v| v.as_f64() as f32).or_else(|| ov_opt.as_ref().and_then(|o| o.brightness)).unwrap_or(0.48);
        let has_ref = parsed.get("has_ref").map(|v| v.as_bool()).unwrap_or(true);
        let speed_used = ov_opt.as_ref().map(|o| o.speed).unwrap_or(1.0);
        let pause_ms_used = ov_opt.as_ref().map(|o| o.pause_ms).unwrap_or(110);
        let chunks = if ov_opt.is_some() || parsed.get("pause_ms").is_some() {
            split_sentences_for_cadence(&txt)
        } else {
            vec![txt]
        };
        let dna = SpeakerDna { f0_hz, brightness, rms: 0.15, bands: [0.0; 12] };
        let (samples, voice_used, blend_val, pitch_ratio, chunk_cnt) = match synthesize_kokoro_chunks(warm, fab, &chunks, &dna, has_ref, ov_opt.as_ref()) {
            Ok(r) => r,
            Err(e) => return (false, err_json(&e)),
        };
        let wav = encode_wav_pcm16(&samples, 16_000);
        let dur_ms = ((samples.len() as u64) * 1000 / 16_000) as i64;
        let mut m = BTreeMap::new();
        m.insert("ok".into(), GridVal::Bool(true));
        m.insert("mode".into(), GridVal::Str("synth".into()));
        m.insert("engine".into(), GridVal::Str("k12-pure-rust-ort".into()));
        m.insert("asr_engine".into(), GridVal::Str("parakeet-ctc-110m+vc12_ctc".into()));
        m.insert("zero_python".into(), GridVal::Bool(true));
        m.insert("zero_whisper".into(), GridVal::Bool(true));
        m.insert("voice_used".into(), GridVal::Str(voice_used));
        m.insert("blend".into(), blend_val);
        m.insert("speed".into(), GridVal::Float(speed_used as f64));
        m.insert("pause_ms".into(), GridVal::Int(pause_ms_used as i64));
        m.insert("chunks".into(), GridVal::Int(chunk_cnt as i64));
        m.insert("pitch_ratio".into(), GridVal::Float(pitch_ratio as f64));
        m.insert("duration_ms".into(), GridVal::Int(dur_ms));
        m.insert("elapsed_ms".into(), GridVal::Int(t0.elapsed().as_millis() as i64));
        m.insert("wav_bytes".into(), GridVal::Int(wav.len() as i64));
        m.insert("wav_b64".into(), GridVal::Str(b64_encode(&wav)));
        return (true, GridVal::map(m).to_json());
    }

    let audio_url = get_s("audio_url");
    let direct_url = get_s("url");
    let page_url = get_s("page_url");
    let fallback_text = get_s("text");
    let mut ctx_text = get_s("ctx_text");
    let mut caption = get_s("caption");
    let mut author = get_s("author");
    let mut strategy = get_s("strategy");
    let has_url = !audio_url.trim().is_empty() || !direct_url.trim().is_empty() || !page_url.trim().is_empty();
    let strict_audio = parsed
        .get("strict_audio")
        .map(|v| v.as_bool())
        .unwrap_or(has_url);

    let is_html_page = |u: &str| {
        let l = u.to_ascii_lowercase();
        l.contains("/reel/") || l.contains("/p/") || l.contains("/tv/") || l.contains("/shorts/") || l.contains("/watch")
    };

    let mut pcm_opt: Option<Vec<f32>> = None;
    let mut src_mode = "no_audio";
    if !audio_url.trim().is_empty() && !is_html_page(&audio_url) {
        if let Some((p, sm)) = decode_media_pcm16k(&audio_url) {
            pcm_opt = Some(p);
            src_mode = sm;
        }
    }
    if pcm_opt.is_none() && !direct_url.trim().is_empty() && !is_html_page(&direct_url) {
        if let Some((p, sm)) = decode_media_pcm16k(&direct_url) {
            pcm_opt = Some(p);
            src_mode = sm;
        }
    }
    if pcm_opt.is_none() && !page_url.trim().is_empty() && !is_html_page(&page_url) {
        if let Some((p, sm)) = decode_media_pcm16k(&page_url) {
            pcm_opt = Some(p);
            src_mode = sm;
        }
    }
    if pcm_opt.is_none() && !page_url.trim().is_empty() && is_html_page(&page_url) {
        if let Ok(GridVal::Map(rm)) = fab.call_grid("VC12", "resolve-media-url", &[GridVal::Str(page_url.clone())]) {
            let fresh_audio = rm.get("audio_url").map(|v| v.as_str_owned()).unwrap_or_default();
            let fresh_url = rm.get("url").map(|v| v.as_str_owned()).unwrap_or_default();
            let cap = rm.get("caption").map(|v| v.as_str_owned()).unwrap_or_default();
            let au = rm.get("author").map(|v| v.as_str_owned()).unwrap_or_default();
            let st = rm.get("strategy").map(|v| v.as_str_owned()).unwrap_or_default();
            if caption.trim().is_empty() && !cap.trim().is_empty() { caption = cap.clone(); }
            if author.trim().is_empty() && !au.trim().is_empty() { author = au; }
            if strategy.trim().is_empty() && !st.trim().is_empty() { strategy = st; }
            if ctx_text.trim().is_empty() && !cap.trim().is_empty() { ctx_text = cap; }
            if !fresh_audio.trim().is_empty() {
                if let Some((p, _)) = decode_media_pcm16k(&fresh_audio) {
                    pcm_opt = Some(p);
                    src_mode = "resolved_audio_ffmpeg";
                }
            }
            if pcm_opt.is_none() && !fresh_url.trim().is_empty() && fresh_url != fresh_audio {
                if let Some((p, _)) = decode_media_pcm16k(&fresh_url) {
                    pcm_opt = Some(p);
                    src_mode = "resolved_ffmpeg";
                }
            }
        }
    }

    if pcm_opt.is_none() && strict_audio {
        let mut m = BTreeMap::new();
        m.insert("ok".into(), GridVal::Bool(false));
        m.insert("engine".into(), GridVal::Str("k12-pure-rust-ort".into()));
        m.insert("asr_engine".into(), GridVal::Str("parakeet-ctc-110m+vc12_ctc".into()));
        m.insert("zero_python".into(), GridVal::Bool(true));
        m.insert("zero_whisper".into(), GridVal::Bool(true));
        m.insert("grids".into(), grids_val());
        m.insert("src_mode".into(), GridVal::Str("no_audio".into()));
        m.insert("caption".into(), GridVal::Str(caption));
        m.insert("author".into(), GridVal::Str(author));
        m.insert("strategy".into(), GridVal::Str(strategy));
        m.insert("elapsed_ms".into(), GridVal::Int(t0.elapsed().as_millis() as i64));
        m.insert("error".into(), GridVal::Str("video_audio_extract_failed".into()));
        return (true, GridVal::map(m).to_json());
    }

    // Fast STT-only path: skips Speaker DNA scan, Kokoro TTS, espeak-ng, and WAV encoding (~1.5-3s warm)
    if mode == "stt" {
        let (transcript, raw_transcript, audio_sec) = if let Some(ref pcm) = pcm_opt {
            let sec = ((pcm.len() as f64) / 16_000.0 * 10.0).round() / 10.0;
            match transcribe_parakeet_ctc(warm, pcm, fab, &ctx_text) {
                Ok((tr, raw_tr)) => (tr, raw_tr, sec),
                Err(e) => return (false, err_json(&format!("asr_err:{e}"))),
            }
        } else {
            (String::new(), String::new(), 0.0)
        };
        let mut m = BTreeMap::new();
        m.insert("ok".into(), GridVal::Bool(true));
        m.insert("mode".into(), GridVal::Str("stt".into()));
        m.insert("engine".into(), GridVal::Str("k12-pure-rust-ort".into()));
        m.insert("asr_engine".into(), GridVal::Str("parakeet-ctc-110m+vc12_ctc".into()));
        m.insert("zero_python".into(), GridVal::Bool(true));
        m.insert("zero_whisper".into(), GridVal::Bool(true));
        m.insert("grids".into(), grids_val());
        m.insert("src_mode".into(), GridVal::Str(src_mode.into()));
        m.insert("transcript".into(), GridVal::Str(transcript));
        m.insert("raw_transcript".into(), GridVal::Str(raw_transcript));
        m.insert("caption".into(), GridVal::Str(caption));
        m.insert("author".into(), GridVal::Str(author));
        m.insert("strategy".into(), GridVal::Str(strategy));
        m.insert("audio_sec".into(), GridVal::Float(audio_sec));
        m.insert("elapsed_ms".into(), GridVal::Int(t0.elapsed().as_millis() as i64));
        return (true, GridVal::map(m).to_json());
    }

    let has_ref = pcm_opt.is_some();
    let (dna, mut transcript, raw_transcript) = if let Some(ref pcm) = pcm_opt {
        let dna_slice = &pcm[..pcm.len().min(192_000)];
        let d = extract_speaker_dna(dna_slice, 16_000);
        match transcribe_parakeet_ctc(warm, pcm, fab, &ctx_text) {
            Ok((tr, raw_tr)) => (d, tr, raw_tr),
            Err(e) => return (false, err_json(&format!("asr_err:{e}"))),
        }
    } else {
        (SpeakerDna { f0_hz: 140.0, brightness: 0.48, rms: 0.15, bands: [0.0; 12] }, String::new(), String::new())
    };
    if transcript.trim().is_empty() && !strict_audio {
        transcript = fallback_text;
    }
    if transcript.trim().is_empty() {
        let mut m = BTreeMap::new();
        m.insert("ok".into(), GridVal::Bool(false));
        m.insert("engine".into(), GridVal::Str("k12-pure-rust-ort".into()));
        m.insert("asr_engine".into(), GridVal::Str("parakeet-ctc-110m+vc12_ctc".into()));
        m.insert("zero_python".into(), GridVal::Bool(true));
        m.insert("zero_whisper".into(), GridVal::Bool(true));
        m.insert("grids".into(), grids_val());
        m.insert("src_mode".into(), GridVal::Str(src_mode.into()));
        m.insert("error".into(), GridVal::Str(if has_ref { "no_speech_in_video" } else { "no_spoken_text_extracted" }.into()));
        return (true, GridVal::map(m).to_json());
    }

    let split_fn = if mode == "first" { "split-text-fast" } else { "split-text" };
    let chunks: Vec<String> = match fab.call_grid("VC12", split_fn, &[GridVal::Str(transcript.clone())]) {
        Ok(GridVal::List(xs)) => xs.iter().map(|v| v.as_str_owned()).filter(|s| !s.trim().is_empty()).collect(),
        _ => vec![transcript.clone()],
    };
    let synth_slice = if mode == "first" && !chunks.is_empty() { &chunks[0..1] } else { &chunks[..] };
    let (samples, voice_used, blend_val, pitch_ratio, chunk_cnt) = match synthesize_kokoro_chunks(warm, fab, synth_slice, &dna, has_ref, None) {
        Ok(r) => r,
        Err(e) => return (false, err_json(&e)),
    };
    let wav = encode_wav_pcm16(&samples, 16_000);
    let dur_ms = ((samples.len() as u64) * 1000 / 16_000) as i64;
    let bands_val = GridVal::list(
        dna.bands
            .iter()
            .map(|&b| GridVal::Float(((b * 1000.0).round() / 1000.0) as f64))
            .collect(),
    );
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(true));
    if mode == "first" {
        m.insert("mode".into(), GridVal::Str("first".into()));
        m.insert("chunk_idx".into(), GridVal::Int(0));
        m.insert("total_chunks".into(), GridVal::Int(chunks.len() as i64));
        m.insert("chunks".into(), GridVal::list(chunks.into_iter().map(GridVal::Str).collect()));
    } else {
        m.insert("chunks".into(), GridVal::Int(chunk_cnt as i64));
    }
    m.insert("engine".into(), GridVal::Str("k12-pure-rust-ort".into()));
    m.insert("asr_engine".into(), GridVal::Str("parakeet-ctc-110m+vc12_ctc".into()));
    m.insert("zero_python".into(), GridVal::Bool(true));
    m.insert("zero_whisper".into(), GridVal::Bool(true));
    m.insert("grids".into(), grids_val());
    m.insert("src_mode".into(), GridVal::Str(src_mode.into()));
    m.insert("transcript".into(), GridVal::Str(transcript));
    if !raw_transcript.is_empty() {
        m.insert("raw_transcript".into(), GridVal::Str(raw_transcript));
    }
    m.insert("has_ref".into(), GridVal::Bool(has_ref));
    m.insert("f0_hz".into(), GridVal::Float(((dna.f0_hz * 10.0).round() / 10.0) as f64));
    m.insert("brightness".into(), GridVal::Float(((dna.brightness * 100.0).round() / 100.0) as f64));
    m.insert("rms".into(), GridVal::Float(((dna.rms * 10000.0).round() / 10000.0) as f64));
    m.insert("bands".into(), bands_val);
    m.insert("voice_used".into(), GridVal::Str(voice_used));
    m.insert("blend".into(), blend_val);
    m.insert("pitch_ratio".into(), GridVal::Float(pitch_ratio as f64));
    m.insert("duration_ms".into(), GridVal::Int(dur_ms));
    m.insert("elapsed_ms".into(), GridVal::Int(t0.elapsed().as_millis() as i64));
    m.insert("wav_bytes".into(), GridVal::Int(wav.len() as i64));
    m.insert("wav_b64".into(), GridVal::Str(b64_encode(&wav)));
    (true, GridVal::map(m).to_json())
}

pub fn clone_voice_with_fabric(body_json: &str, fab: &mut GridFabric) -> (bool, String) {
    let mut warm = match WarmVoiceEngine::open() {
        Ok(w) => w,
        Err(e) => return (false, err_json(&e)),
    };
    clone_voice_warm(body_json, fab, &mut warm)
}

fn now_secs_u64() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn run_voice_worker(cold_path: &Path, idle_secs: u64) {
    let mut fab = match GridFabric::open_cold(cold_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("VOICE_WORKER_COLD_ERR: {e}");
            std::process::exit(1);
        }
    };
    let last_req = Arc::new(AtomicU64::new(now_secs_u64()));
    let busy = Arc::new(AtomicBool::new(false));
    if idle_secs > 0 {
        let lr = Arc::clone(&last_req);
        let bz = Arc::clone(&busy);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                if !bz.load(Ordering::Acquire) && now_secs_u64().saturating_sub(lr.load(Ordering::Acquire)) >= idle_secs {
                    std::process::exit(0);
                }
            }
        });
    }
    let mut warm_opt: Option<WarmVoiceEngine> = None;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else { break; };
        let req = line.trim();
        if req.is_empty() { continue; }
        busy.store(true, Ordering::Release);
        last_req.store(now_secs_u64(), Ordering::Release);
        let _ = fab.refresh_if_stale();
        let resp = if warm_opt.is_none() {
            match WarmVoiceEngine::open() {
                Ok(w) => {
                    warm_opt = Some(w);
                    clone_voice_warm(req, &mut fab, warm_opt.as_mut().unwrap()).1
                }
                Err(e) => err_json(&e),
            }
        } else {
            clone_voice_warm(req, &mut fab, warm_opt.as_mut().unwrap()).1
        };
        busy.store(false, Ordering::Release);
        last_req.store(now_secs_u64(), Ordering::Release);
        if writeln!(out, "{resp}").is_err() || out.flush().is_err() {
            break;
        }
    }
}
