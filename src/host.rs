//! K12 Pure-Grid OS Host I/O (HTTP server, stream proxy, static/public serving, native fetch hooks).
//! Compiled on non-`wasm32` targets only.
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use crate::vm::{GridFabric, GridVal};
pub type NativeBytesSink = extern "C" fn(ctx: *mut c_void, data: *const u8, len: usize);
pub type NativeFetchCb = extern "C" fn(
    url_ptr: *const u8,
    url_len: usize,
    post_ptr: *const u8,
    post_len: usize,
    ua_ptr: *const u8,
    ua_len: usize,
    sink: NativeBytesSink,
    sink_ctx: *mut c_void,
) -> i32;
pub type NativeStreamCb = extern "C" fn(
    url_ptr: *const u8,
    url_len: usize,
    ua_ptr: *const u8,
    ua_len: usize,
    range_ptr: *const u8,
    range_len: usize,
    max_bytes: usize,
    sink: NativeBytesSink,
    sink_ctx: *mut c_void,
) -> i32;
static NATIVE_FETCH_CB: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static NATIVE_STREAM_CB: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
#[cfg_attr(not(k12_lib), allow(dead_code))]
pub fn set_native_fetch_cb(cb: Option<NativeFetchCb>) {
    let ptr = cb.map(|f| f as *mut c_void).unwrap_or(std::ptr::null_mut());
    NATIVE_FETCH_CB.store(ptr, Ordering::SeqCst);
}
#[cfg_attr(not(k12_lib), allow(dead_code))]
pub fn set_native_stream_cb(cb: Option<NativeStreamCb>) {
    let ptr = cb.map(|f| f as *mut c_void).unwrap_or(std::ptr::null_mut());
    NATIVE_STREAM_CB.store(ptr, Ordering::SeqCst);
}
extern "C" fn vec_sink(ctx: *mut c_void, data: *const u8, len: usize) {
    if ctx.is_null() || data.is_null() || len == 0 {
        return;
    }
    const MAX_CAP: usize = 64 * 1024 * 1024;
    unsafe {
        let buf = &mut *(ctx as *mut Vec<u8>);
        if buf.len() >= MAX_CAP {
            return;
        }
        let take = len.min(MAX_CAP - buf.len());
        buf.extend_from_slice(std::slice::from_raw_parts(data, take));
    }
}
pub fn default_cold_path() -> PathBuf {
    if let Ok(p) = std::env::var("K12_COLD_FILE") { return PathBuf::from(p); }
    let exe_rel = std::env::current_exe().ok().and_then(|p| p.parent().and_then(|d| d.parent()).and_then(|d| d.parent()).map(|d| d.join("k12_cold.k12f")));
    if let Some(p) = exe_rel { if p.exists() { return p; } }
    PathBuf::from("k12_cold.k12f")
}
enum PreparedHttpResp {
    PackPublic { bytes: Vec<u8>, ct: String, cc: String },
    LocalFile { full_path: PathBuf, ct: String, cc: String, range: Option<String>, head_only: bool },
    StreamProxy(BTreeMap<String, GridVal>),
    VoiceClone(BTreeMap<String, GridVal>),
    VoiceProfile(BTreeMap<String, GridVal>),
    Research(BTreeMap<String, GridVal>),
    LlmGen(BTreeMap<String, GridVal>),
    PageProxy(BTreeMap<String, GridVal>),
    StudioRender(StudioRenderJob),
    PreviewPng(String),
    Standard { status: i64, headers: String, body: String },
}
static RENDER_ACTIVE: AtomicUsize = AtomicUsize::new(0);
static RENDER_SEQ: AtomicUsize = AtomicUsize::new(0);
struct RenderGuard;
impl Drop for RenderGuard {
    fn drop(&mut self) { RENDER_ACTIVE.store(0, Ordering::Release); }
}
struct TmpDirGuard(PathBuf);
impl Drop for TmpDirGuard {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}
pub struct StudioRenderJob {
    _guard: Option<RenderGuard>,
    result: Result<(String, bool, bool, Option<PathBuf>), (i64, String)>,
}
fn b64_decode_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    out
}
fn extract_wav_pcm16_f32(wav: &[u8]) -> Option<(Vec<f32>, u32)> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" { return None; }
    let mut pos = 12usize;
    let mut sr = 16_000u32;
    let mut ch = 1u16;
    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let sz = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]) as usize;
        pos += 8;
        if pos + sz > wav.len() { break; }
        if id == b"fmt " && sz >= 16 {
            ch = u16::from_le_bytes([wav[pos + 2], wav[pos + 3]]).max(1);
            sr = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]).max(8000);
        } else if id == b"data" {
            let n = sz / 2;
            let mut out = Vec::with_capacity(n / ch as usize);
            let mut i = 0usize;
            while i + (ch as usize) <= n {
                let s = i16::from_le_bytes([wav[pos + i * 2], wav[pos + i * 2 + 1]]) as f32 / 32768.0;
                out.push(s);
                i += ch as usize;
            }
            return Some((out, sr));
        }
        pos += sz + (sz & 1);
    }
    None
}
fn resample_linear(src: &[f32], src_sr: u32, dst_sr: u32) -> Vec<f32> {
    if src_sr == dst_sr || src.is_empty() { return src.to_vec(); }
    let n = ((src.len() as u64) * (dst_sr as u64) / (src_sr as u64)) as usize;
    let ratio = src_sr as f64 / dst_sr as f64;
    (0..n).map(|i| {
        let p = i as f64 * ratio;
        let i0 = (p as usize).min(src.len() - 1);
        let i1 = (i0 + 1).min(src.len() - 1);
        let f = (p - i0 as f64) as f32;
        src[i0] + (src[i1] - src[i0]) * f
    }).collect()
}
pub fn synth_abc_pcm16k(events: &[GridVal], dur_s: f64, speech_span: Option<(f64, f64)>, base_vol: f64, duck_db: f64) -> Vec<f32> {
    const SR: usize = 16_000;
    let total = ((dur_s.max(0.5) * SR as f64).round() as usize).min(SR * 30);
    let mut buf = vec![0.0f32; total];
    let mut rng: u32 = 0x9E37_79B9;
    let mut rand_f = || -> f32 {
        rng ^= rng << 13; rng ^= rng >> 17; rng ^= rng << 5;
        ((rng as f32) / (u32::MAX as f32)) * 2.0 - 1.0
    };
    let pi2 = std::f32::consts::TAU;
    for ev in events {
        let GridVal::Map(em) = ev else { continue; };
        let t0 = em.get("t").map(|v| v.as_f64()).unwrap_or(0.0).max(0.0);
        let d = em.get("d").map(|v| v.as_f64()).unwrap_or(0.2).clamp(0.01, 12.0);
        let hz = em.get("hz").map(|v| v.as_f64()).unwrap_or(220.0) as f32;
        let vel = em.get("vel").map(|v| v.as_f64()).unwrap_or(0.15) as f32;
        let role = em.get("role").map(|v| v.as_str_owned()).unwrap_or_default();
        let i0 = (t0 * SR as f64) as usize;
        let len = (d * SR as f64) as usize;
        if i0 >= total || len == 0 { continue; }
        let i1 = (i0 + len).min(total);
        let mut phase = 0.0f32;
        let mut lp = 0.0f32;
        for i in i0..i1 {
            let lt = (i - i0) as f32 / SR as f32;
            let u = lt / d as f32;
            let s = match role.as_str() {
                "kick" => {
                    let f = 42.0 + 95.0 * (-lt * 26.0).exp();
                    phase += pi2 * f / SR as f32;
                    phase.sin() * (-lt * 14.0).exp()
                }
                "snare" => {
                    let n = rand_f() * (-lt * 28.0).exp();
                    let body = (pi2 * 185.0 * lt).sin() * (-lt * 34.0).exp();
                    n * 0.65 + body * 0.35
                }
                "hat" => {
                    let n = rand_f();
                    let hp = n - lp;
                    lp = lp * 0.7 + n * 0.3;
                    hp * (-lt * 65.0).exp()
                }
                "riser" => {
                    let f = 140.0 + 1800.0 * u * u;
                    phase += pi2 * f / SR as f32;
                    (phase.sin() * 0.35 + rand_f() * 0.25) * u * u * ((1.0 - u) * 8.0).min(1.0)
                }
                "bass" => {
                    phase += pi2 * hz / SR as f32;
                    let raw = phase.sin() * 0.7 + ((phase / std::f32::consts::PI).sin().signum()) * 0.2;
                    lp = lp * 0.82 + raw * 0.18;
                    let env = (lt / 0.015).min(1.0) * (1.0 - u).max(0.0).powf(0.8);
                    lp * env
                }
                "pad" => {
                    let s1 = (pi2 * hz * lt).sin();
                    let s2 = (pi2 * (hz * 1.004) * lt).sin();
                    let env = (lt / 0.22).min(1.0) * ((d as f32 - lt) / 0.35).clamp(0.0, 1.0);
                    (s1 + s2) * 0.5 * env
                }
                _ => {
                    let s1 = (pi2 * hz * lt).sin();
                    let s2 = (pi2 * hz * 2.0 * lt).sin() * 0.25;
                    let env = (lt / 0.012).min(1.0) * (-lt * 4.5).exp();
                    (s1 + s2) * env
                }
            };
            buf[i] += s * vel;
        }
    }
    let duck_lin = 10.0f64.powf(duck_db / 20.0).clamp(0.05, 1.0) as f32;
    let bv = base_vol.clamp(0.0, 1.5) as f32;
    let mut gain = bv;
    for (i, sample) in buf.iter_mut().enumerate() {
        let t = i as f64 / SR as f64;
        let tgt = match speech_span {
            Some((a, b)) if t >= a - 0.12 && t <= b + 0.22 => bv * duck_lin,
            _ => bv,
        };
        let coef = if tgt < gain { 0.0008 } else { 0.0003 };
        gain += (tgt - gain) * coef;
        let tail = ((total - i) as f32 / (SR as f32 * 0.25)).clamp(0.0, 1.0);
        *sample *= gain * tail;
    }
    // Lightweight comb/delay reverb (zero alloc deps, warm Studio space)
    let d1 = SR * 19 / 100; // 190ms
    let d2 = SR * 31 / 100; // 310ms
    for i in d1..total { buf[i] += buf[i - d1] * 0.22; }
    for i in d2..total { buf[i] += buf[i - d2] * 0.14; }
    buf
}
#[cfg_attr(not(test), allow(dead_code))]
pub fn build_studio_audio_and_align(fab: &mut GridFabric, raw_body: &str) -> Result<(GridVal, Vec<u8>, bool), (i64, String)> {
    build_studio_audio_and_align_with_voice(fab, raw_body, None)
}
pub fn build_studio_audio_and_align_with_voice(fab: &mut GridFabric, raw_body: &str, pre_voice_wav: Option<&[u8]>) -> Result<(GridVal, Vec<u8>, bool), (i64, String)> {
    const SR: u32 = 16_000;
    let parsed = crate::vm::json_parse(raw_body)
        .map_err(|e| (400, format!("{{\"ok\":false,\"error\":\"invalid_json\",\"detail\":\"{}\"}}", html_escape_attr(&e))))?;
    let GridVal::Map(pm) = parsed else {
        return Err((400, "{\"ok\":false,\"error\":\"expected_json_object\"}".into()));
    };
    let tl0 = if let Some(inner) = pm.get("timeline") { inner.clone() } else { GridVal::map((*pm).clone()) };
    let ac = match pm.get("audio") { Some(GridVal::Map(am)) => Some((**am).clone()), _ => None };
    let script = ac.as_ref().and_then(|a| a.get("script")).map(|v| v.as_str_owned()).unwrap_or_default();
    let music = ac.as_ref().and_then(|a| a.get("music")).map(|v| v.as_str_owned()).unwrap_or_else(|| "launch-hype".into());
    let bpm = ac.as_ref().and_then(|a| a.get("bpm")).map(|v| v.as_i64()).unwrap_or(122);
    let f0_hz = ac.as_ref().and_then(|a| a.get("f0_hz")).map(|v| v.as_f64()).unwrap_or(140.0);
    let ref_url = ac.as_ref().and_then(|a| a.get("ref_url")).map(|v| v.as_str_owned()).unwrap_or_default();
    let use_voice = ac.as_ref().and_then(|a| a.get("use_voice")).map(|v| v.as_bool()).unwrap_or(!script.trim().is_empty()) && !script.trim().is_empty();
    let voff = 0.3f64;
    let mut voice_pcm: Vec<f32> = Vec::new();
    let mut voice_dur_s = 0.0f64;
    if use_voice {
        if let Some(raw_wav) = pre_voice_wav {
            if let Some((pcm, sr)) = extract_wav_pcm16_f32(raw_wav) {
                voice_pcm = resample_linear(&pcm, sr, SR);
                voice_dur_s = voice_pcm.len() as f64 / SR as f64;
            }
        } else {
            let cold_str = fab.cold_path.as_ref().map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| default_cold_path().to_string_lossy().to_string());
            let mut req = BTreeMap::new();
            req.insert("text".into(), GridVal::Str(script.clone()));
            req.insert("id".into(), GridVal::Str("studio_vo".into()));
            if !ref_url.trim().is_empty() {
                req.insert("page_url".into(), GridVal::Str(ref_url));
            } else {
                req.insert("mode".into(), GridVal::Str("synth".into()));
                req.insert("f0_hz".into(), GridVal::Float(f0_hz));
                req.insert("has_ref".into(), GridVal::Bool(false));
                if let Some(ref a) = ac {
                    if let Some(v) = a.get("persona") { req.insert("persona".into(), v.clone()); }
                    if let Some(v) = a.get("brightness") { req.insert("brightness".into(), v.clone()); }
                    if let Some(v) = a.get("speed") { req.insert("speed".into(), v.clone()); }
                    if let Some(v) = a.get("pause_ms") { req.insert("pause_ms".into(), v.clone()); }
                }
            }
            let resp_s = call_voice_worker(&cold_str, &GridVal::map(req).to_json())
                .map_err(|e| (503, format!("{{\"ok\":false,\"error\":\"voice_err\",\"detail\":\"{}\"}}", html_escape_attr(&e))))?;
            if let Ok(GridVal::Map(rm)) = crate::vm::json_parse(&resp_s) {
                if rm.get("ok").map(|v| v.as_bool()).unwrap_or(false) {
                    let wb64 = rm.get("wav_b64").map(|v| v.as_str_owned()).unwrap_or_default();
                    let raw_wav = b64_decode_bytes(&wb64);
                    if let Some((pcm, sr)) = extract_wav_pcm16_f32(&raw_wav) {
                        voice_pcm = resample_linear(&pcm, sr, SR);
                        voice_dur_s = voice_pcm.len() as f64 / SR as f64;
                    }
                } else {
                    let er = rm.get("error").map(|v| v.as_str_owned()).unwrap_or_else(|| "voice_failed".into());
                    return Err((502, format!("{{\"ok\":false,\"error\":\"voice_failed\",\"detail\":\"{}\"}}", html_escape_attr(&er))));
                }
            }
        }
    }
    let aligned_val = fab.call_grid("SYNTH12", "align-timeline", &[
        tl0.clone(),
        GridVal::Str(script),
        GridVal::Float(voice_dur_s),
        GridVal::Float(voff),
        GridVal::Str(music.clone()),
        GridVal::Int(bpm),
    ]).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"align_err\",\"detail\":\"{}\"}}", html_escape_attr(&e))))?;
    let GridVal::Map(am) = aligned_val else {
        return Err((500, "{\"ok\":false,\"error\":\"align_bad_type\"}".into()));
    };
    let target_dur = am.get("duration_s").map(|v| v.as_f64()).unwrap_or(9.0).clamp(1.0, 60.0);
    let aligned_tl = am.get("timeline").cloned().unwrap_or(tl0);
    let sc_val = fab.call_grid("ABC12", "make-score", &[GridVal::Str(music), GridVal::Float(target_dur), GridVal::Int(bpm)])
        .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"abc_err\",\"detail\":\"{}\"}}", html_escape_attr(&e))))?;
    let events = match sc_val {
        GridVal::Map(sm) => match sm.get("events") { Some(GridVal::List(es)) => (**es).clone(), _ => Vec::new() },
        _ => Vec::new(),
    };
    let sp = if voice_dur_s > 0.0 { Some((voff, voff + voice_dur_s)) } else { None };
    let mut mix = synth_abc_pcm16k(&events, target_dur, sp, 0.72, -12.0);
    let vo_start = (voff * SR as f64) as usize;
    for (i, &vs) in voice_pcm.iter().enumerate() {
        let idx = vo_start + i;
        if idx < mix.len() { mix[idx] += vs * 0.95; }
    }
    for s in mix.iter_mut() { *s = (*s * 1.1).tanh() * 0.92; }
    let wav = crate::voice::encode_wav_pcm16(&mix, SR);
    Ok((aligned_tl, wav, voice_dur_s > 0.0))
}
fn ffmpeg_bin() -> &'static str {
    static BIN: OnceLock<String> = OnceLock::new();
    BIN.get_or_init(|| {
        for cand in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"] {
            if Path::new(cand).is_file() { return cand.to_string(); }
        }
        "ffmpeg".to_string()
    })
}
fn rsvg_convert_bin() -> Option<&'static str> {
    static BIN: OnceLock<Option<String>> = OnceLock::new();
    BIN.get_or_init(|| {
        for cand in ["/opt/homebrew/bin/rsvg-convert", "/usr/local/bin/rsvg-convert", "/usr/bin/rsvg-convert"] {
            if Path::new(cand).is_file() { return Some(cand.to_string()); }
        }
        let ok = std::process::Command::new("rsvg-convert")
            .arg("--version")
            .output()
            .ok()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok { Some("rsvg-convert".to_string()) } else { None }
    }).as_deref()
}
fn ffmpeg_has_videotoolbox() -> bool {
    static HAS: OnceLock<bool> = OnceLock::new();
    *HAS.get_or_init(|| {
        if !crate::vt_abi::vt_hardware_probe() {
            return false;
        }
        std::process::Command::new(ffmpeg_bin())
            .args(["-hide_banner", "-encoders"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains("h264_videotoolbox"))
            .unwrap_or(false)
    })
}
fn svg_raster_available() -> bool {
    true
}
pub fn prepare_studio_frames(
    fab: &mut GridFabric,
    raw_body: &str,
    force_draft: bool,
) -> Result<(u32, u32, u32, Vec<String>), (i64, String)> {
    let parsed = crate::vm::json_parse(raw_body)
        .map_err(|e| (400, format!("{{\"ok\":false,\"error\":\"invalid_json\",\"detail\":\"{}\"}}", html_escape_attr(&e))))?;
    let GridVal::Map(pm) = parsed else {
        return Err((400, "{\"ok\":false,\"error\":\"expected_json_object\"}".into()));
    };
    let draft = force_draft || pm.get("draft").map(|v| v.as_bool()).unwrap_or(false);
    let tl = if let Some(inner) = pm.get("timeline") { inner.clone() } else { GridVal::map((*pm).clone()) };
    let chk = fab.call_grid("SCAR12", "check-timeline", &[tl.clone()])
        .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"check_err\",\"detail\":\"{}\"}}", html_escape_attr(&e))))?;
    let GridVal::Map(cm) = chk else {
        return Err((400, "{\"ok\":false,\"error\":\"bad_timeline\"}".into()));
    };
    if !cm.get("ok").map(|v| v.as_bool()).unwrap_or(false) {
        return Err((400, GridVal::map((*cm).clone()).to_json()));
    }
    let fps = (cm.get("fps").map(|v| v.as_i64()).unwrap_or(30)).clamp(1, 60) as u32;
    let tf = cm.get("total_frames").map(|v| v.as_i64()).unwrap_or(1).max(1) as usize;
    if tf > 1440 {
        return Err((400, format!("{{\"ok\":false,\"error\":\"too_many_frames\",\"total_frames\":{tf},\"max_frames\":1440}}")));
    }
    let (mut w, mut h) = match cm.get("size") {
        Some(GridVal::List(sz)) if sz.len() >= 2 => (sz[0].as_i64().max(16) as u32, sz[1].as_i64().max(16) as u32),
        _ => (1080u32, 1920u32),
    };
    let max_side = if draft { 960u32 } else { 1920u32 };
    if w.max(h) > max_side {
        if w >= h {
            h = ((h as u64 * max_side as u64) / w as u64).max(16) as u32;
            w = max_side;
        } else {
            w = ((w as u64 * max_side as u64) / h as u64).max(16) as u32;
            h = max_side;
        }
    }
    w = (w & !1).max(16);
    h = (h & !1).max(16);
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8);
    let frames = if tf >= 48 && workers > 1 {
        let chunk_sz = (tf + workers - 1) / workers;
        let parts: Vec<Result<Vec<String>, (i64, String)>> = std::thread::scope(|s| {
            let mut hs = Vec::new();
            let mut start = 0usize;
            while start < tf {
                let end = (start + chunk_sz).min(tf);
                let mut tfab = fab.clone();
                let ttl = tl.clone();
                hs.push(s.spawn(move || -> Result<Vec<String>, (i64, String)> {
                    let mut out = Vec::with_capacity(end - start);
                    for fi in start..end {
                        let svg = tfab.call_grid("SCAR12_REN", "render-frame", &[ttl.clone(), GridVal::Int(fi as i64)])
                            .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"frame_err\",\"frame\":{fi},\"detail\":\"{}\"}}", html_escape_attr(&e))))?
                            .as_str_owned();
                        out.push(svg);
                    }
                    Ok(out)
                }));
                start = end;
            }
            hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err((500, "{\"ok\":false,\"error\":\"frame_worker_panic\"}".into())))).collect()
        });
        let mut all = Vec::with_capacity(tf);
        for pr in parts { all.extend(pr?); }
        all
    } else {
        let mut out = Vec::with_capacity(tf);
        for fi in 0..tf {
            let svg = fab.call_grid("SCAR12_REN", "render-frame", &[tl.clone(), GridVal::Int(fi as i64)])
                .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"frame_err\",\"frame\":{fi},\"detail\":\"{}\"}}", html_escape_attr(&e))))?
                .as_str_owned();
            out.push(svg);
        }
        out
    };
    Ok((fps, w, h, frames))
}
fn toolbox_ffmpeg_args(
    fab: &mut GridFabric,
    w: u32,
    h: u32,
    fps: u32,
    wav_path: Option<&Path>,
    out_path: &Path,
) -> Option<Vec<String>> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let has_vt = ffmpeg_has_videotoolbox();
    let tgt = fab.call_grid(
        "TOOLBOX12",
        "detect-target",
        &[GridVal::Str(os.into()), GridVal::Str(arch.into()), GridVal::Bool(has_vt), GridVal::Bool(false), GridVal::Bool(false)],
    ).ok()?;
    let plan = fab.call_grid(
        "TOOLBOX12",
        "encode-plan",
        &[tgt, GridVal::Int(w as i64), GridVal::Int(h as i64), GridVal::Int(fps as i64), GridVal::Bool(wav_path.is_some())],
    ).ok()?;
    let arr = match plan {
        GridVal::Map(m) => match m.get("ffmpeg_args") {
            Some(GridVal::List(xs)) => xs.clone(),
            _ => return None,
        },
        _ => return None,
    };
    let mut out = Vec::with_capacity(arr.len());
    for v in arr.iter() {
        let s = v.as_str_owned();
        if s == "mix.wav" {
            if let Some(wp) = wav_path { out.push(wp.to_string_lossy().into_owned()); }
        } else if s == "out.mp4" {
            out.push(out_path.to_string_lossy().into_owned());
        } else {
            out.push(s);
        }
    }
    Some(out)
}
pub fn encode_svgs_to_mp4_with_plan(
    fps: u32,
    out_w: u32,
    out_h: u32,
    frames: &[String],
    audio_wav: Option<&[u8]>,
    grid_args: Option<Vec<String>>,
) -> Result<Vec<u8>, (i64, String)> {
    if !svg_raster_available() {
        return Err((501, "{\"ok\":false,\"error\":\"svg_decoder_unavailable_use_vps\"}".into()));
    }
    let seq = RENDER_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("k12_vid_{}_{}", std::process::id(), seq));
    let _guard = TmpDirGuard(dir.clone());
    fs::create_dir_all(&dir).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"tmpdir_err\",\"detail\":\"{e}\"}}")))?;
    let out_path = dir.join("out.mp4");
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8);
    if std::env::var("K12_USE_RSVG").ok().as_deref() != Some("1") {
        let wav_path = if let Some(wav) = audio_wav {
            let wp = dir.join("mix.wav");
            fs::write(&wp, wav).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"wav_write_err\",\"detail\":\"{e}\"}}")))?;
            Some(wp)
        } else {
            None
        };
        let mut cmd = std::process::Command::new(ffmpeg_bin());
        if let Some(ref ga) = grid_args {
            let mut replaced = Vec::with_capacity(ga.len());
            for a in ga {
                if a == "mix.wav" {
                    if let Some(ref wp) = wav_path { replaced.push(wp.to_string_lossy().into_owned()); }
                } else if a == "out.mp4" {
                    replaced.push(out_path.to_string_lossy().into_owned());
                } else {
                    replaced.push(a.clone());
                }
            }
            cmd.args(&replaced);
        } else {
            let use_vt = ffmpeg_has_videotoolbox();
            let sz_arg = format!("{out_w}x{out_h}");
            let fps_arg = fps.to_string();
            cmd.args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &sz_arg, "-r", &fps_arg, "-i", "-"]);
            if let Some(ref wp) = wav_path {
                cmd.args(["-i", &wp.to_string_lossy()]);
            }
            if use_vt {
                cmd.args(["-c:v", "h264_videotoolbox", "-b:v", "4500k", "-pix_fmt", "yuv420p"]);
            } else {
                cmd.args(["-c:v", "libx264", "-preset", "ultrafast", "-crf", "22", "-pix_fmt", "yuv420p"]);
            }
            if wav_path.is_some() {
                cmd.args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
            }
            cmd.args(["-movflags", "+faststart", &out_path.to_string_lossy()]);
        }
        cmd.stdin(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"ffmpeg_spawn_err\",\"detail\":\"{e}\"}}")))?;
        let mut stdin = std::io::BufWriter::with_capacity(4 * 1024 * 1024, child.stdin.take().ok_or_else(|| (500, "{\"ok\":false,\"error\":\"ffmpeg_stdin_missing\"}".to_string()))?);
        let batch_sz = (workers * 2).max(4);
        for batch in frames.chunks(batch_sz) {
            let bufs: Vec<Result<Vec<u8>, String>> = std::thread::scope(|s| {
                let hs: Vec<_> = batch.iter().map(|svg| s.spawn(move || crate::raster::render_svg_to_rgba(svg, out_w, out_h))).collect();
                hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("raster_panic".into()))).collect()
            });
            for br in bufs {
                let rgba = br.map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"raster_err\",\"detail\":\"{}\"}}", html_escape_attr(&e))))?;
                if let Err(e) = std::io::Write::write_all(&mut stdin, &rgba) {
                    drop(stdin);
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err((500, format!("{{\"ok\":false,\"error\":\"ffmpeg_pipe_err\",\"detail\":\"{e}\"}}")));
                }
            }
        }
        drop(stdin);
        let out = child.wait_with_output().map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"ffmpeg_wait_err\",\"detail\":\"{e}\"}}")))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).chars().take(240).collect::<String>();
            return Err((500, format!("{{\"ok\":false,\"error\":\"ffmpeg_fail\",\"detail\":\"{}\"}}", html_escape_attr(&err))));
        }
        return fs::read(&out_path).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"mp4_read_err\",\"detail\":\"{e}\"}}")));
    }
    if let Some(rsvg) = rsvg_convert_bin() {
        let ow = out_w.to_string();
        let oh = out_h.to_string();
        let indexed: Vec<(usize, &String)> = frames.iter().enumerate().collect();
        let chunk_size = ((indexed.len() + workers - 1) / workers.max(1)).max(1);
        let errs: Vec<Result<(), (i64, String)>> = std::thread::scope(|s| {
            let handles: Vec<_> = indexed.chunks(chunk_size).map(|slice| {
                let d_ref = &dir;
                let ow_ref = &ow;
                let oh_ref = &oh;
                s.spawn(move || -> Result<(), (i64, String)> {
                    for &(idx, svg) in slice {
                        let svg_p = d_ref.join(format!("f_{idx:04}.svg"));
                        let png_p = d_ref.join(format!("f_{idx:04}.png"));
                        fs::write(&svg_p, svg.as_bytes())
                            .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"svg_write_err\",\"detail\":\"{e}\"}}")))?;
                        let out = std::process::Command::new(rsvg)
                            .args(["-w", ow_ref, "-h", oh_ref, "-f", "png", "-o", &png_p.to_string_lossy(), &svg_p.to_string_lossy()])
                            .output()
                            .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"rsvg_spawn_err\",\"detail\":\"{e}\"}}")))?;
                        let _ = fs::remove_file(&svg_p);
                        if !out.status.success() {
                            let err = String::from_utf8_lossy(&out.stderr).chars().take(240).collect::<String>();
                            return Err((500, format!("{{\"ok\":false,\"error\":\"rsvg_fail\",\"frame\":{idx},\"detail\":\"{}\"}}", html_escape_attr(&err))));
                        }
                    }
                    Ok(())
                })
            }).collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err((500, "{\"ok\":false,\"error\":\"rsvg_worker_panic\"}".into())))).collect()
        });
        for er in errs { er?; }
        let wav_path = if let Some(wav) = audio_wav {
            let wp = dir.join("mix.wav");
            fs::write(&wp, wav).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"wav_write_err\",\"detail\":\"{e}\"}}")))?;
            Some(wp)
        } else {
            None
        };
        let run_png_to_mp4 = |use_vt: bool| -> Result<(), (i64, String)> {
            let mut cmd = std::process::Command::new(ffmpeg_bin());
            let pat = dir.join("f_%04d.png");
            cmd.args(["-y", "-v", "error", "-framerate", &fps.to_string(), "-i", &pat.to_string_lossy()]);
            if let Some(ref wp) = wav_path {
                cmd.args(["-i", &wp.to_string_lossy()]);
            }
            if use_vt {
                cmd.args(["-c:v", "h264_videotoolbox", "-b:v", "4500k", "-pix_fmt", "yuv420p"]);
            } else {
                cmd.args(["-c:v", "libx264", "-preset", "ultrafast", "-crf", "22", "-pix_fmt", "yuv420p"]);
            }
            if wav_path.is_some() {
                cmd.args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
            }
            cmd.args(["-movflags", "+faststart", &out_path.to_string_lossy()]);
            let out = cmd.output()
                .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"ffmpeg_spawn_err\",\"detail\":\"{e}\"}}")))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).chars().take(240).collect::<String>();
                return Err((500, format!("{{\"ok\":false,\"error\":\"ffmpeg_fail\",\"detail\":\"{}\"}}", html_escape_attr(&err))));
            }
            Ok(())
        };
        if ffmpeg_has_videotoolbox() {
            if run_png_to_mp4(true).is_err() {
                run_png_to_mp4(false)?;
            }
        } else {
            run_png_to_mp4(false)?;
        }
        return fs::read(&out_path).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"mp4_read_err\",\"detail\":\"{e}\"}}")));
    }
    let vf = format!("scale={out_w}:{out_h}");
    if frames.len() >= 48 && workers > 1 {
        let chunk_size = (frames.len() + workers - 1) / workers;
        let chunks: Vec<(usize, &[String])> = frames.chunks(chunk_size).enumerate().collect();
        let seg_results: Vec<Result<PathBuf, (i64, String)>> = std::thread::scope(|s| {
            let handles: Vec<_> = chunks.iter().map(|&(wi, slice)| {
                let d_ref = &dir;
                let vf_ref = &vf;
                s.spawn(move || -> Result<PathBuf, (i64, String)> {
                    let cd = d_ref.join(format!("c_{wi}"));
                    fs::create_dir_all(&cd).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"tmpdir_err\",\"detail\":\"{e}\"}}")))?;
                    for (j, svg) in slice.iter().enumerate() {
                        fs::write(cd.join(format!("f_{j:04}.svg")), svg.as_bytes())
                            .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"svg_write_err\",\"detail\":\"{e}\"}}")))?;
                    }
                    let seg_p = d_ref.join(format!("seg_{wi}.mp4"));
                    let pat = cd.join("f_%04d.svg");
                    let out = std::process::Command::new(ffmpeg_bin())
                        .args([
                            "-y", "-v", "error",
                            "-framerate", &fps.to_string(),
                            "-i", &pat.to_string_lossy(),
                            "-vf", vf_ref,
                            "-c:v", "libx264", "-preset", "ultrafast", "-crf", "22",
                            "-pix_fmt", "yuv420p", "-r", &fps.to_string(),
                            "-video_track_timescale", "30000",
                            &seg_p.to_string_lossy(),
                        ])
                        .output()
                        .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"ffmpeg_spawn_err\",\"detail\":\"{e}\"}}")))?;
                    if !out.status.success() {
                        let err = String::from_utf8_lossy(&out.stderr).chars().take(240).collect::<String>();
                        return Err((500, format!("{{\"ok\":false,\"error\":\"ffmpeg_fail\",\"detail\":\"{}\"}}", html_escape_attr(&err))));
                    }
                    Ok(seg_p)
                })
            }).collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err((500, "{\"ok\":false,\"error\":\"worker_panic\"}".into())))).collect()
        });
        let mut list_txt = String::new();
        for sr in seg_results {
            let sp = sr?;
            list_txt.push_str(&format!("file '{}'\n", sp.to_string_lossy()));
        }
        let lp = dir.join("list.txt");
        fs::write(&lp, list_txt.as_bytes()).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"list_write_err\",\"detail\":\"{e}\"}}")))?;
        let mut cmd = std::process::Command::new(ffmpeg_bin());
        cmd.args(["-y", "-v", "error", "-f", "concat", "-safe", "0", "-i", &lp.to_string_lossy()]);
        if let Some(wav) = audio_wav {
            let wp = dir.join("mix.wav");
            fs::write(&wp, wav).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"wav_write_err\",\"detail\":\"{e}\"}}")))?;
            cmd.args(["-i", &wp.to_string_lossy()]);
        }
        cmd.args(["-c:v", "copy"]);
        if audio_wav.is_some() {
            cmd.args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
        }
        cmd.args(["-movflags", "+faststart", &out_path.to_string_lossy()]);
        let out = cmd.output().map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"ffmpeg_spawn_err\",\"detail\":\"{e}\"}}")))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).chars().take(240).collect::<String>();
            return Err((500, format!("{{\"ok\":false,\"error\":\"ffmpeg_concat_fail\",\"detail\":\"{}\"}}", html_escape_attr(&err))));
        }
        return fs::read(&out_path).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"mp4_read_err\",\"detail\":\"{e}\"}}")));
    }
    for (i, svg) in frames.iter().enumerate() {
        fs::write(dir.join(format!("f_{i:04}.svg")), svg.as_bytes())
            .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"svg_write_err\",\"detail\":\"{e}\"}}")))?;
    }
    let pat = dir.join("f_%04d.svg");
    let mut cmd = std::process::Command::new(ffmpeg_bin());
    cmd.args(["-y", "-v", "error", "-framerate", &fps.to_string(), "-i", &pat.to_string_lossy()]);
    if let Some(wav) = audio_wav {
        let wp = dir.join("mix.wav");
        fs::write(&wp, wav).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"wav_write_err\",\"detail\":\"{e}\"}}")))?;
        cmd.args(["-i", &wp.to_string_lossy()]);
    }
    cmd.args(["-vf", &vf, "-c:v", "libx264", "-preset", "ultrafast", "-crf", "22", "-pix_fmt", "yuv420p"]);
    if audio_wav.is_some() {
        cmd.args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
    }
    cmd.args(["-movflags", "+faststart", &out_path.to_string_lossy()]);
    let out = cmd.output()
        .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"ffmpeg_spawn_err\",\"detail\":\"{e}\"}}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).chars().take(240).collect::<String>();
        return Err((500, format!("{{\"ok\":false,\"error\":\"ffmpeg_fail\",\"detail\":\"{}\"}}", html_escape_attr(&err))));
    }
    fs::read(&out_path).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"mp4_read_err\",\"detail\":\"{e}\"}}")))
}
pub fn render_svg_to_png(svg: &str) -> Result<Vec<u8>, (i64, String)> {
    if !svg_raster_available() {
        return Err((501, "{\"ok\":false,\"error\":\"svg_decoder_unavailable_use_vps\"}".into()));
    }
    let seq = RENDER_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("k12_png_{}_{}", std::process::id(), seq));
    let _guard = TmpDirGuard(dir.clone());
    fs::create_dir_all(&dir).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"tmpdir_err\",\"detail\":\"{e}\"}}")))?;
    let in_p = dir.join("in.svg");
    let out_p = dir.join("out.png");
    fs::write(&in_p, svg.as_bytes()).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"svg_write_err\",\"detail\":\"{e}\"}}")))?;
    let out = if let Some(rsvg) = rsvg_convert_bin() {
        std::process::Command::new(rsvg)
            .args(["-f", "png", "-o", &out_p.to_string_lossy(), &in_p.to_string_lossy()])
            .output()
            .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"rsvg_spawn_err\",\"detail\":\"{e}\"}}")))?
    } else {
        std::process::Command::new(ffmpeg_bin())
            .args(["-y", "-v", "error", "-i", &in_p.to_string_lossy(), "-frames:v", "1", &out_p.to_string_lossy()])
            .output()
            .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"ffmpeg_spawn_err\",\"detail\":\"{e}\"}}")))?
    };
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).chars().take(240).collect::<String>();
        return Err((500, format!("{{\"ok\":false,\"error\":\"svg_png_fail\",\"detail\":\"{}\"}}", html_escape_attr(&err))));
    }
    fs::read(&out_p).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"png_read_err\",\"detail\":\"{e}\"}}")))
}
fn handle_preview_png<W: Write>(svg: String, writer: &mut W) {
    match render_svg_to_png(&svg) {
        Ok(bytes) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            let _ = writer.write_all(head.as_bytes());
            let _ = writer.write_all(&bytes);
            let _ = writer.flush();
        }
        Err((st, body)) => {
            let hdr = "Content-Type: application/json\r\nCache-Control: no-store\r\n";
            write_prepared_standard(writer, st, hdr, &body);
        }
    }
}
pub fn render_timeline_to_mp4_with_voice(fab: &mut GridFabric, raw_body: &str, force_draft: bool, pre_voice_wav: Option<&[u8]>) -> Result<Vec<u8>, (i64, String)> {
    let has_audio = crate::vm::json_parse(raw_body)
        .ok()
        .and_then(|v| match v { GridVal::Map(m) => m.get("audio").cloned(), _ => None })
        .is_some();
    if has_audio {
        let (aligned_tl, wav, _) = build_studio_audio_and_align_with_voice(fab, raw_body, pre_voice_wav)?;
        let mut wrap = BTreeMap::new();
        wrap.insert("timeline".into(), aligned_tl);
        wrap.insert("draft".into(), GridVal::Bool(force_draft));
        let (fps, w, h, frames) = prepare_studio_frames(fab, &GridVal::map(wrap).to_json(), force_draft)?;
        let gargs = toolbox_ffmpeg_args(fab, w, h, fps, Some(Path::new("mix.wav")), Path::new("out.mp4"));
        encode_svgs_to_mp4_with_plan(fps, w, h, &frames, Some(&wav), gargs)
    } else {
        let (fps, w, h, frames) = prepare_studio_frames(fab, raw_body, force_draft)?;
        let gargs = toolbox_ffmpeg_args(fab, w, h, fps, None, Path::new("out.mp4"));
        encode_svgs_to_mp4_with_plan(fps, w, h, &frames, None, gargs)
    }
}
fn handle_studio_render<W: Write>(job: StudioRenderJob, writer: &mut W) {
    let mut is_audio = false;
    let encoded: Result<Vec<u8>, (i64, String)> = match &job.result {
        Err(e) => Err(e.clone()),
        Ok((raw_body, draft, audio_only, cold_opt)) => {
            is_audio = *audio_only;
            (|| {
                if !*audio_only && !svg_raster_available() {
                    return Err((501, "{\"ok\":false,\"error\":\"svg_decoder_unavailable_use_vps\"}".into()));
                }
                let seq = RENDER_SEQ.fetch_add(1, Ordering::Relaxed);
                let dir = std::env::temp_dir().join(format!("k12_vid_{}_{}", std::process::id(), seq));
                let _td = TmpDirGuard(dir.clone());
                fs::create_dir_all(&dir).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"tmpdir_err\",\"detail\":\"{e}\"}}")))?;
                let tl_path = dir.join("tl.json");
                let out_path = dir.join(if *audio_only { "out.wav" } else { "out.mp4" });
                fs::write(&tl_path, raw_body.as_bytes())
                    .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"tl_write_err\",\"detail\":\"{e}\"}}")))?;
                let mut pre_wav_path: Option<PathBuf> = None;
                if let Ok(GridVal::Map(pm)) = crate::vm::json_parse(raw_body) {
                    if let Some(GridVal::Map(am)) = pm.get("audio") {
                        let script = am.get("script").map(|v| v.as_str_owned()).unwrap_or_default();
                        let ref_url = am.get("ref_url").map(|v| v.as_str_owned()).unwrap_or_default();
                        let use_voice = am.get("use_voice").map(|v| v.as_bool()).unwrap_or(!script.trim().is_empty()) && !script.trim().is_empty();
                        let f0_hz = am.get("f0_hz").map(|v| v.as_f64()).unwrap_or(140.0);
                        if use_voice && ref_url.trim().is_empty() {
                            let cold_str = cold_opt.as_ref().map(|p| p.to_string_lossy().to_string())
                                .unwrap_or_else(|| default_cold_path().to_string_lossy().to_string());
                            let mut vreq = BTreeMap::new();
                            vreq.insert("mode".into(), GridVal::Str("synth".into()));
                            vreq.insert("text".into(), GridVal::Str(script));
                            vreq.insert("id".into(), GridVal::Str("studio_vo".into()));
                            vreq.insert("f0_hz".into(), GridVal::Float(f0_hz));
                            vreq.insert("has_ref".into(), GridVal::Bool(false));
                            if let Some(v) = am.get("persona") { vreq.insert("persona".into(), v.clone()); }
                            if let Some(v) = am.get("brightness") { vreq.insert("brightness".into(), v.clone()); }
                            if let Some(v) = am.get("speed") { vreq.insert("speed".into(), v.clone()); }
                            if let Some(v) = am.get("pause_ms") { vreq.insert("pause_ms".into(), v.clone()); }
                            if let Ok(resp_s) = call_voice_worker(&cold_str, &GridVal::map(vreq).to_json()) {
                                if let Ok(GridVal::Map(rm)) = crate::vm::json_parse(&resp_s) {
                                    if rm.get("ok").map(|v| v.as_bool()).unwrap_or(false) {
                                        let raw_wav = b64_decode_bytes(&rm.get("wav_b64").map(|v| v.as_str_owned()).unwrap_or_default());
                                        if raw_wav.len() > 44 {
                                            let wp = dir.join("pre_voice.wav");
                                            if fs::write(&wp, &raw_wav).is_ok() { pre_wav_path = Some(wp); }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let exe = std::env::current_exe()
                    .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"exe_err\",\"detail\":\"{e}\"}}")))?;
                let mut cmd = std::process::Command::new(exe);
                cmd.arg(if *audio_only { "--render-audio" } else { "--render-video" }).arg(&tl_path).arg(&out_path);
                if !*audio_only && *draft { cmd.arg("--draft"); }
                if let Some(ref wp) = pre_wav_path { cmd.arg("--voice-wav").arg(wp); }
                if let Some(ref cp) = cold_opt { cmd.arg("--cold").arg(cp); }
                let out = cmd.output()
                    .map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"spawn_err\",\"detail\":\"{e}\"}}")))?;
                if !out.status.success() {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    let st = if err.contains("(400)") { 400 } else if err.contains("(501)") { 501 } else if err.contains("(503)") { 503 } else { 500 };
                    let body = err.find('{').map(|i| err[i..].to_string())
                        .unwrap_or_else(|| format!("{{\"ok\":false,\"error\":\"render_fail\",\"detail\":\"{}\"}}", html_escape_attr(&err.chars().take(200).collect::<String>())));
                    return Err((st, body));
                }
                fs::read(&out_path).map_err(|e| (500, format!("{{\"ok\":false,\"error\":\"out_read_err\",\"detail\":\"{e}\"}}")))
            })()
        }
    };
    drop(job);
    match encoded {
        Ok(bytes) => {
            let (ct, fnm) = if is_audio { ("audio/wav", "k12_studio.wav") } else { ("video/mp4", "k12_studio.mp4") };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Disposition: attachment; filename=\"{fnm}\"\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            let _ = writer.write_all(head.as_bytes());
            let _ = writer.write_all(&bytes);
            let _ = writer.flush();
        }
        Err((st, body)) => {
            let hdr = "Content-Type: application/json\r\nCache-Control: no-store\r\n";
            write_prepared_standard(writer, st, hdr, &body);
        }
    }
}
pub fn html_escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}
fn strip_meta_csp_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(pos) = {
        let low = rest.to_ascii_lowercase();
        low.find("<meta")
    } {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(gt) = tail.find('>') {
            let tag = &tail[..=gt];
            let tlow = tag.to_ascii_lowercase();
            let is_csp = tlow.contains("http-equiv") && tlow.contains("content-security-policy");
            if !is_csp {
                out.push_str(tag);
            }
            rest = &tail[gt + 1..];
        } else {
            out.push_str(tail);
            return out;
        }
    }
    out.push_str(rest);
    out
}
pub fn inject_page_head(html: &str, inj: &str) -> String {
    let cleaned = strip_meta_csp_tags(html);
    let low = cleaned.to_ascii_lowercase();
    if let Some(hi) = low.find("<head") {
        let after = &low[hi..];
        let next_ok = after.as_bytes().get(5).map(|b| matches!(b, b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/')).unwrap_or(false);
        if next_ok {
            if let Some(gt) = cleaned[hi..].find('>') {
                let split = hi + gt + 1;
                let mut out = String::with_capacity(cleaned.len() + inj.len());
                out.push_str(&cleaned[..split]);
                out.push_str(inj);
                out.push_str(&cleaned[split..]);
                return out;
            }
        }
    }
    format!("{inj}{cleaned}")
}
fn handle_page_proxy<W: Write>(pp: &BTreeMap<String, GridVal>, writer: &mut W, fab_lock: Option<&Arc<Mutex<GridFabric>>>) {
    if crate::sandbox::is_sandboxed() {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_by_sandbox\"}");
        return;
    }
    let get_s = |k: &str| pp.get(k).map(|v| v.as_str_owned()).unwrap_or_default();
    let get_b = |k: &str| pp.get(k).map(|v| v.as_bool()).unwrap_or(false);
    let url = get_s("url");
    let u = url.trim();
    let valid = !u.is_empty() && u.len() <= 2048 && !u.starts_with('-') && !u.contains(['\r', '\n', '\0']);
    let Some(host) = (if valid { extract_fetch_host(u) } else { None }) else {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_page_host\"}");
        return;
    };
    if is_ssrf_ip_host(&host, false).is_some() {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_page_host\"}");
        return;
    }
    let ipv4 = get_b("ipv4");
    let ua_c = clean_hdr_val(&get_s("ua"), 96);
    let ua = if ua_c.is_empty() { "K12-Pure/1.0" } else { ua_c.as_str() };
    let out_bytes = {
        let mut fguard = fab_lock.and_then(|l| l.lock().ok());
        match curl_fetch_checked(
            u, None, ua,
            &["Accept: text/html,application/xhtml+xml,*/*;q=0.8"],
            "=http,https", ipv4, "10", "2097152", false, fguard.as_deref_mut(),
        ) {
            Ok((eff, bytes)) => (eff, bytes),
            Err(e) if e.starts_with("blocked_") || e == "invalid_scheme" || e == "invalid_url" => {
                write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_page_host\"}");
                return;
            }
            Err(_) => {
                write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"page_fetch_failed\"}");
                return;
            }
        }
    };
    let (eff_url, _emb, content_type, body_bytes) = parse_curl_http_output(&out_bytes.1, &out_bytes.0);
    let Some(eh) = extract_fetch_host(&eff_url) else {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_page_host\"}");
        return;
    };
    if is_ssrf_ip_host(&eh, false).is_some() {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_page_host\"}");
        return;
    }
    if let Some(lock) = fab_lock {
        if let Ok(mut f) = lock.lock() {
            if query_grid_fetch_policy(&mut f, &eh).blocked {
                write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_page_host\"}");
                return;
            }
            if matches!(f.call_grid("BR12_AD", "is-ad-url", &[GridVal::Str(eff_url.clone())]), Ok(GridVal::Bool(true))) {
                write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_ad_page\"}");
                return;
            }
        }
    }
    let ct_low = content_type.to_ascii_lowercase();
    if !ct_low.is_empty() && !ct_low.contains("text/html") && !ct_low.contains("application/xhtml") {
        write_simple_json(writer, "415 Unsupported Media Type", "{\"ok\":false,\"error\":\"not_html_page\"}");
        return;
    }
    let html_str = String::from_utf8_lossy(&body_bytes[..body_bytes.len().min(2_097_152)]);
    let mut inj = format!("<base href=\"{}\">", html_escape_attr(&eff_url));
    if get_b("ad_on") {
        inj.push_str(&get_s("css"));
        inj.push_str(&get_s("sh").replace("__K12_PROXY__", concat!("/api/proxy/", "asset?u=")));
    }
    inj.push_str(&get_s("nav"));
    let final_html = inject_page_head(&html_str, &inj);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nContent-Security-Policy: sandbox allow-scripts allow-forms;\r\nX-Frame-Options: SAMEORIGIN\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        final_html.len()
    );
    let _ = writer.write_all(head.as_bytes());
    let _ = writer.write_all(final_html.as_bytes());
    let _ = writer.flush();
}
pub(crate) fn is_safe_public_url(u: &str) -> bool {
    let t = u.trim();
    if t.is_empty() || t.len() > 4096 || t.starts_with('-') || t.contains(['\r', '\n', '\0']) {
        return false;
    }
    let Some(host) = extract_fetch_host(t) else { return false; };
    is_ssrf_ip_host(&host, false).is_none()
}
static VOICE_ACTIVE: AtomicUsize = AtomicUsize::new(0);
struct VoiceGuard;
impl Drop for VoiceGuard {
    fn drop(&mut self) { VOICE_ACTIVE.fetch_sub(1, Ordering::AcqRel); }
}
static RESEARCH_ACTIVE: AtomicUsize = AtomicUsize::new(0);
struct ResearchGuard;
impl Drop for ResearchGuard {
    fn drop(&mut self) { RESEARCH_ACTIVE.fetch_sub(1, Ordering::AcqRel); }
}
static LLM_ACTIVE: AtomicUsize = AtomicUsize::new(0);
struct LlmGuard;
impl Drop for LlmGuard {
    fn drop(&mut self) { LLM_ACTIVE.fetch_sub(1, Ordering::AcqRel); }
}
struct LlmWorker {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    model_dir: String,
}
static LLM_WORKER: OnceLock<Mutex<Option<LlmWorker>>> = OnceLock::new();
fn spawn_llm_worker(model_dir: &str) -> Result<LlmWorker, String> {
    let exe = std::env::current_exe().map_err(|_| "missing_current_exe".to_string())?;
    let mut child = std::process::Command::new(exe)
        .args(["--llm-worker", "--model-dir", model_dir, "--idle", "180"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn_llm_worker_failed:{e}"))?;
    let stdin = child.stdin.take().ok_or("missing_llm_stdin")?;
    let stdout = BufReader::new(child.stdout.take().ok_or("missing_llm_stdout")?);
    Ok(LlmWorker { child, stdin, stdout, model_dir: model_dir.to_string() })
}
fn call_llm_worker(model_dir: &str, body: &str) -> Result<String, String> {
    let clean = body.replace(['\r', '\n'], " ");
    let slot = LLM_WORKER.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().map_err(|_| "llm_worker_poisoned".to_string())?;
    for attempt in 0..2 {
        let need_spawn = match guard.as_mut() {
            None => true,
            Some(w) => w.model_dir != model_dir || w.child.try_wait().ok().flatten().is_some(),
        };
        if need_spawn {
            if let Some(mut old) = guard.take() {
                let _ = old.child.kill();
                let _ = old.child.wait();
            }
            *guard = Some(spawn_llm_worker(model_dir)?);
        }
        let w = guard.as_mut().unwrap();
        let write_ok = w.stdin.write_all(clean.as_bytes()).is_ok()
            && w.stdin.write_all(b"\n").is_ok()
            && w.stdin.flush().is_ok();
        let mut resp = String::new();
        let read_ok = write_ok && matches!(w.stdout.read_line(&mut resp), Ok(n) if n > 0);
        if read_ok && !resp.trim().is_empty() {
            return Ok(resp.trim().to_string());
        }
        if let Some(mut dead) = guard.take() {
            let _ = dead.child.kill();
            let _ = dead.child.wait();
        }
        if attempt == 1 {
            return Err("empty_llm_worker_output".into());
        }
    }
    Err("llm_worker_retry_exhausted".into())
}
fn handle_llm_gen<W: Write>(lm: &BTreeMap<String, GridVal>, writer: &mut W, fab_lock: Option<&Arc<Mutex<GridFabric>>>) {
    if LLM_ACTIVE.fetch_add(1, Ordering::AcqRel) >= 2 {
        LLM_ACTIVE.fetch_sub(1, Ordering::AcqRel);
        write_simple_json(writer, "503 Service Unavailable", "{\"ok\":false,\"model\":\"TF12-v10-1.5B-HQ4-LoRA\",\"zero_python\":true,\"error\":\"llm_busy\"}");
        return;
    }
    let _lg = LlmGuard;
    let raw_body = lm.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
    let model_dir = lm.get("model_dir").map(|v| v.as_str_owned()).filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::llm::default_llm_dir().to_string_lossy().to_string());
    let mut enriched_body = raw_body.clone();
    if let Ok(GridVal::Map(pm)) = crate::vm::json_parse(&raw_body) {
        let mut req_map = (*pm).clone();
        // Never allow callers to spoof system-prompt RAG context or metadata.
        req_map.remove("context");
        req_map.remove("rag_hits");
        req_map.remove("rag_sources");
        let rag_on = req_map.get("rag").map(|v| v.as_bool()).unwrap_or(true);
        let prompt = req_map.get("prompt").map(|v| v.as_str_owned()).unwrap_or_default();
        if prompt.chars().count() > 2000 {
            write_simple_json(writer, "400 Bad Request", "{\"ok\":false,\"model\":\"TF12-v10-1.5B-HQ4-LoRA\",\"zero_python\":true,\"error\":\"prompt_too_long\"}");
            return;
        }
        let max_tok = req_map.get("max_tokens").map(|v| v.as_i64()).unwrap_or(48).clamp(1, 128);
        req_map.insert("max_tokens".into(), GridVal::Int(max_tok));
        if let Some(lock) = fab_lock {
            if !prompt.trim().is_empty() {
                if let Ok(mut f) = lock.lock() {
                    if let Ok(GridVal::Map(hm)) = f.call_grid(
                        "HHJ12",
                        "inspect-prompt",
                        &[GridVal::Str("_llm_req".into()), GridVal::Str(prompt.clone()), GridVal::Bool(false)],
                    ) {
                        let flagged = hm.get("flagged").map(|v| v.as_bool()).unwrap_or(false);
                        let ok = hm.get("ok").map(|v| v.as_bool()).unwrap_or(true);
                        if flagged || !ok {
                            write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"model\":\"TF12-v10-1.5B-HQ4-LoRA\",\"zero_python\":true,\"error\":\"hhj12_prompt_blocked\"}");
                            return;
                        }
                    }
                }
            }
            if rag_on && !prompt.trim().is_empty() {
                let want_ig = {
                    let ql = prompt.to_ascii_lowercase();
                    ql.contains("reel") || ql.contains("instagram") || ql.contains("ig:")
                };
                if let Ok(mut f) = lock.lock() {
                    if let Ok(GridVal::List(hits)) = f.call_grid("CL12", "bm25-search", &[GridVal::Str(prompt.clone()), GridVal::Int(5)]) {
                        let mut lines = Vec::new();
                        let mut srcs = Vec::new();
                        for h in hits.iter() {
                            let GridVal::Map(hm) = h else { continue; };
                            let cov = hm.get("coverage").map(|v| v.as_f64()).unwrap_or(0.0);
                            let sc = hm.get("score").map(|v| v.as_f64()).unwrap_or(0.0);
                            let key = hm.get("key").map(|v| v.as_str_owned()).unwrap_or_default();
                            let txt = hm.get("text").map(|v| v.as_str_owned()).unwrap_or_default();
                            if cov < 0.75 || sc < 3.0 || txt.trim().is_empty() { continue; }
                            if !want_ig && key.starts_with("ig:") { continue; }
                            let clip: String = txt.replace(['\r', '\n'], " ").chars().take(100).collect();
                            lines.push(format!("- {clip}"));
                            srcs.push(GridVal::Str(key));
                            if lines.len() >= 3 { break; }
                        }
                        if !lines.is_empty() {
                            req_map.insert("context".into(), GridVal::Str(lines.join("\n")));
                            req_map.insert("rag_hits".into(), GridVal::Int(srcs.len() as i64));
                            req_map.insert("rag_sources".into(), GridVal::list(srcs));
                        }
                    }
                }
            }
        }
        enriched_body = GridVal::map(req_map).to_json();
    }
    match call_llm_worker(&model_dir, &enriched_body) {
        Ok(resp_json) => {
            let st = if resp_json.contains("\"ok\":false") { "500 Internal Server Error" } else { "200 OK" };
            write_simple_json(writer, st, &resp_json);
        }
        Err(e) => {
            let msg = format!("{{\"ok\":false,\"model\":\"TF12-v10-1.5B-HQ4-LoRA\",\"zero_python\":true,\"error\":\"{e}\"}}");
            write_simple_json(writer, "500 Internal Server Error", &msg);
        }
    }
}
struct VoiceWorker {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    cold: String,
}
static VOICE_WORKER: OnceLock<Mutex<Option<VoiceWorker>>> = OnceLock::new();
fn spawn_voice_worker(cold_str: &str) -> Result<VoiceWorker, String> {
    let exe = std::env::current_exe().map_err(|_| "missing_current_exe".to_string())?;
    let mut child = std::process::Command::new(exe)
        .args(["--voice-worker", "--cold", cold_str, "--idle", "180"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn_voice_worker_failed:{e}"))?;
    let stdin = child.stdin.take().ok_or("missing_worker_stdin")?;
    let stdout = BufReader::new(child.stdout.take().ok_or("missing_worker_stdout")?);
    Ok(VoiceWorker { child, stdin, stdout, cold: cold_str.to_string() })
}
fn call_voice_worker(cold_str: &str, body: &str) -> Result<String, String> {
    let clean = body.replace(['\r', '\n'], " ");
    let slot = VOICE_WORKER.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().map_err(|_| "voice_worker_poisoned".to_string())?;
    for attempt in 0..2 {
        let need_spawn = match guard.as_mut() {
            None => true,
            Some(w) => w.cold != cold_str || w.child.try_wait().ok().flatten().is_some(),
        };
        if need_spawn {
            if let Some(mut old) = guard.take() {
                let _ = old.child.kill();
                let _ = old.child.wait();
            }
            *guard = Some(spawn_voice_worker(cold_str)?);
        }
        let w = guard.as_mut().unwrap();
        let write_ok = w.stdin.write_all(clean.as_bytes()).is_ok()
            && w.stdin.write_all(b"\n").is_ok()
            && w.stdin.flush().is_ok();
        let mut resp = String::new();
        let read_ok = write_ok && matches!(w.stdout.read_line(&mut resp), Ok(n) if n > 0);
        if read_ok && !resp.trim().is_empty() {
            return Ok(resp.trim().to_string());
        }
        if let Some(mut dead) = guard.take() {
            let _ = dead.child.kill();
            let _ = dead.child.wait();
        }
        if attempt == 1 {
            return Err("empty_voice_worker_output".into());
        }
    }
    Err("voice_worker_retry_exhausted".into())
}
fn handle_voice_clone<W: Write>(vc: &BTreeMap<String, GridVal>, writer: &mut W, fab_lock: Option<&Arc<Mutex<GridFabric>>>) {
    if VOICE_ACTIVE.fetch_add(1, Ordering::AcqRel) >= 4 {
        VOICE_ACTIVE.fetch_sub(1, Ordering::AcqRel);
        write_simple_json(writer, "503 Service Unavailable", "{\"ok\":false,\"engine\":\"k12-pure-rust-ort\",\"zero_python\":true,\"error\":\"voice_busy\"}");
        return;
    }
    let _vg = VoiceGuard;
    let body = vc.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
    let id = vc.get("id").map(|v| v.as_str_owned()).unwrap_or_else(|| "k12".into());
    let cold_str = vc.get("cold_path").map(|v| v.as_str_owned()).filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_cold_path().to_string_lossy().to_string());
    let resp_json = match call_voice_worker(&cold_str, &body) {
        Ok(s) => s,
        Err(e) => {
            let msg = format!("{{\"ok\":false,\"engine\":\"k12-pure-rust-ort\",\"zero_python\":true,\"zero_whisper\":true,\"error\":\"{e}\"}}");
            write_simple_json(writer, "500 Internal Server Error", &msg);
            return;
        }
    };
    if let Some(lock) = fab_lock {
        if let Ok(GridVal::Map(rm)) = crate::vm::json_parse(&resp_json) {
            let ok = rm.get("ok").map(|v| v.as_bool()).unwrap_or(false);
            let mode = rm.get("mode").map(|v| v.as_str_owned()).unwrap_or_default();
            if ok && mode == "stt" {
                let tr = rm.get("transcript").map(|v| v.as_str_owned()).unwrap_or_default();
                if let Ok(mut f) = lock.lock() {
                    let _ = f.call_grid(
                        "AS12",
                        "store-transcript",
                        &[
                            GridVal::Str(id),
                            GridVal::Str(tr),
                            GridVal::Str("vc12_parakeet_ctc".into()),
                            GridVal::Bool(false),
                        ],
                    );
                }
            } else if ok && mode != "synth" {
                let f0 = rm.get("f0_hz").map(|v| v.as_f64()).unwrap_or(150.0);
                let rms = rm.get("rms").map(|v| v.as_f64()).unwrap_or(0.2);
                let bands = rm.get("bands").cloned().unwrap_or_else(|| GridVal::list(vec![]));
                let tr = rm.get("transcript").map(|v| v.as_str_owned()).unwrap_or_default();
                if let Ok(mut f) = lock.lock() {
                    let _ = f.call_grid(
                        "VC12",
                        "commit-clone",
                        &[
                            GridVal::Str(id),
                            GridVal::Float(f0),
                            bands,
                            GridVal::Float(rms),
                            GridVal::Str(tr),
                            GridVal::Bool(false),
                        ],
                    );
                }
            }
        }
    }
    write_simple_json(writer, "200 OK", &resp_json);
}
fn valid_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && !id.starts_with('.')
        && !id.contains("..")
        && !id.to_ascii_lowercase().contains("secret")
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}
fn load_profiles_vec(vp_dir: &Path) -> Vec<GridVal> {
    let p = vp_dir.join("profiles.json");
    let Ok(txt) = fs::read_to_string(&p) else { return Vec::new(); };
    match crate::vm::json_parse(&txt) {
        Ok(GridVal::List(xs)) => (*xs).clone(),
        _ => Vec::new(),
    }
}
fn save_profiles_vec(vp_dir: &Path, items: &[GridVal]) -> Result<(), String> {
    fs::create_dir_all(vp_dir).map_err(|e| format!("mkdir_err:{e}"))?;
    let tmp = vp_dir.join("profiles.json.tmp");
    let dst = vp_dir.join("profiles.json");
    let body = GridVal::list(items.to_vec()).to_json();
    fs::write(&tmp, body.as_bytes()).map_err(|e| format!("write_err:{e}"))?;
    fs::rename(&tmp, &dst).map_err(|e| format!("rename_err:{e}"))?;
    Ok(())
}
fn handle_voice_profile<W: Write>(vp: &BTreeMap<String, GridVal>, writer: &mut W) {
    let get_s = |k: &str| vp.get(k).map(|v| v.as_str_owned()).unwrap_or_default();
    let action = get_s("action");
    let cold_str = vp.get("cold_path").map(|v| v.as_str_owned()).filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_cold_path().to_string_lossy().to_string());
    let base_dir = Path::new(&cold_str).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let vp_dir = base_dir.join("voice_profiles");
    if action == "list" {
        let items = load_profiles_vec(&vp_dir);
        let mut resp = BTreeMap::new();
        resp.insert("ok".into(), GridVal::Bool(true));
        resp.insert("profiles".into(), GridVal::list(items));
        write_simple_json(writer, "200 OK", &GridVal::map(resp).to_json());
        return;
    }
    if action == "delete" {
        let id = get_s("id");
        if !valid_profile_id(&id) {
            write_simple_json(writer, "400 Bad Request", "{\"ok\":false,\"error\":\"invalid_profile_id\"}");
            return;
        }
        let wav_p = vp_dir.join(format!("{id}.wav"));
        let _ = fs::remove_file(&wav_p);
        let mut items = load_profiles_vec(&vp_dir);
        items.retain(|v| match v {
            GridVal::Map(m) => m.get("id").map(|x| x.as_str_owned()).as_deref() != Some(id.as_str()),
            _ => true,
        });
        if let Err(e) = save_profiles_vec(&vp_dir, &items) {
            let msg = format!("{{\"ok\":false,\"error\":\"save_failed\",\"detail\":{}}}", GridVal::Str(e).to_json());
            write_simple_json(writer, "500 Internal Server Error", &msg);
            return;
        }
        let mut resp = BTreeMap::new();
        resp.insert("ok".into(), GridVal::Bool(true));
        resp.insert("deleted".into(), GridVal::Str(id));
        resp.insert("profiles".into(), GridVal::list(items));
        write_simple_json(writer, "200 OK", &GridVal::map(resp).to_json());
        return;
    }
    if action == "save" {
        let id = get_s("id");
        if !valid_profile_id(&id) {
            write_simple_json(writer, "400 Bad Request", "{\"ok\":false,\"error\":\"invalid_profile_id\"}");
            return;
        }
        let label_raw: String = get_s("label").trim().chars().filter(|c| !c.is_control()).take(64).collect();
        let label = if label_raw.is_empty() { id.clone() } else { label_raw };
        let notes: String = get_s("notes").trim().chars().filter(|c| !c.is_control()).take(200).collect();
        let wav_b64 = get_s("wav_b64");
        let wav = b64_decode_bytes(&wav_b64);
        if wav.len() < 4_000 || wav.len() > 3_145_728 {
            write_simple_json(writer, "400 Bad Request", "{\"ok\":false,\"error\":\"invalid_wav_size\"}");
            return;
        }
        let Some((pcm, sr)) = extract_wav_pcm16_f32(&wav) else {
            write_simple_json(writer, "400 Bad Request", "{\"ok\":false,\"error\":\"invalid_wav_pcm16\"}");
            return;
        };
        let dur_s = pcm.len() as f64 / sr as f64;
        if !(0.8..=65.0).contains(&dur_s) {
            write_simple_json(writer, "400 Bad Request", "{\"ok\":false,\"error\":\"invalid_wav_duration\"}");
            return;
        }
        let pcm16k = resample_linear(&pcm, sr, 16_000);
        let dna = crate::voice::extract_speaker_dna(&pcm16k, 16_000);
        let sha = crate::vm::sha256_bytes_hex(&wav);
        let created_at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        if let Err(e) = fs::create_dir_all(&vp_dir) {
            let msg = format!("{{\"ok\":false,\"error\":\"mkdir_failed\",\"detail\":{}}}", GridVal::Str(e.to_string()).to_json());
            write_simple_json(writer, "500 Internal Server Error", &msg);
            return;
        }
        let fname = format!("{id}.wav");
        let wav_p = vp_dir.join(&fname);
        if let Err(e) = fs::write(&wav_p, &wav) {
            let msg = format!("{{\"ok\":false,\"error\":\"write_wav_failed\",\"detail\":{}}}", GridVal::Str(e.to_string()).to_json());
            write_simple_json(writer, "500 Internal Server Error", &msg);
            return;
        }
        let mut entry = BTreeMap::new();
        entry.insert("id".into(), GridVal::Str(id.clone()));
        entry.insert("label".into(), GridVal::Str(label));
        entry.insert("notes".into(), GridVal::Str(notes));
        entry.insert("file".into(), GridVal::Str(fname));
        entry.insert("bytes".into(), GridVal::Int(wav.len() as i64));
        entry.insert("duration_s".into(), GridVal::Float((dur_s * 100.0).round() / 100.0));
        entry.insert("sample_rate".into(), GridVal::Int(sr as i64));
        entry.insert("f0_hz".into(), GridVal::Float(((dna.f0_hz as f64) * 10.0).round() / 10.0));
        entry.insert("brightness".into(), GridVal::Float(((dna.brightness as f64) * 1000.0).round() / 1000.0));
        entry.insert("rms".into(), GridVal::Float(((dna.rms as f64) * 1000.0).round() / 1000.0));
        entry.insert("sha256".into(), GridVal::Str(sha));
        entry.insert("created_at".into(), GridVal::Int(created_at));
        let entry_val = GridVal::map(entry);
        let mut items = load_profiles_vec(&vp_dir);
        items.retain(|v| match v {
            GridVal::Map(m) => m.get("id").map(|x| x.as_str_owned()).as_deref() != Some(id.as_str()),
            _ => true,
        });
        items.insert(0, entry_val.clone());
        if items.len() > 32 { items.truncate(32); }
        if let Err(e) = save_profiles_vec(&vp_dir, &items) {
            let msg = format!("{{\"ok\":false,\"error\":\"save_index_failed\",\"detail\":{}}}", GridVal::Str(e).to_json());
            write_simple_json(writer, "500 Internal Server Error", &msg);
            return;
        }
        let mut resp = BTreeMap::new();
        resp.insert("ok".into(), GridVal::Bool(true));
        resp.insert("profile".into(), entry_val);
        resp.insert("profiles".into(), GridVal::list(items));
        write_simple_json(writer, "200 OK", &GridVal::map(resp).to_json());
        return;
    }
    write_simple_json(writer, "400 Bad Request", "{\"ok\":false,\"error\":\"unknown_voice_profile_action\"}");
}
fn handle_research<W: Write>(rm: &BTreeMap<String, GridVal>, writer: &mut W, _fab_lock: Option<&Arc<Mutex<GridFabric>>>) {
    if RESEARCH_ACTIVE.fetch_add(1, Ordering::AcqRel) >= 4 {
        RESEARCH_ACTIVE.fetch_sub(1, Ordering::AcqRel);
        write_simple_json(writer, "503 Service Unavailable", "{\"ok\":false,\"error\":\"research_busy\"}");
        return;
    }
    let _rg = ResearchGuard;
    let t0 = std::time::Instant::now();
    let get_s = |k: &str| rm.get(k).map(|v| v.as_str_owned()).unwrap_or_default();
    let url = get_s("url");
    let q = get_s("q");
    let stt_on = rm.get("stt").map(|v| v.as_bool()).unwrap_or(!url.trim().is_empty());
    let id = {
        let s = get_s("id");
        if s.trim().is_empty() { "k12_res".to_string() } else { s }
    };
    let cold_str = rm.get("cold_path").map(|v| v.as_str_owned()).filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_cold_path().to_string_lossy().to_string());
    let mut ctx_map = BTreeMap::new();
    let mut stt_ms: i64 = 0;
    if stt_on && !url.trim().is_empty() {
        let mut req = BTreeMap::new();
        req.insert("mode".into(), GridVal::Str("stt".into()));
        req.insert("page_url".into(), GridVal::Str(url.clone()));
        req.insert("id".into(), GridVal::Str(id));
        let stt_req = GridVal::map(req).to_json();
        let ts = std::time::Instant::now();
        match call_voice_worker(&cold_str, &stt_req) {
            Ok(resp) => {
                stt_ms = ts.elapsed().as_millis() as i64;
                if let Ok(GridVal::Map(sm)) = crate::vm::json_parse(&resp) {
                    for k in ["ok", "transcript", "raw_transcript", "caption", "author", "strategy", "src_mode", "audio_sec", "error", "elapsed_ms"] {
                        if let Some(v) = sm.get(k) {
                            ctx_map.insert(k.to_string(), v.clone());
                        }
                    }
                }
            }
            Err(e) => {
                stt_ms = ts.elapsed().as_millis() as i64;
                ctx_map.insert("ok".into(), GridVal::Bool(false));
                ctx_map.insert("error".into(), GridVal::Str(e));
            }
        }
    }
    ctx_map.insert("stt_ms".into(), GridVal::Int(stt_ms));
    let input = if !url.trim().is_empty() { url } else { q };
    let mut fab = match GridFabric::open_cold(Path::new(&cold_str)) {
        Ok(f) => f,
        Err(e) => {
            let msg = format!("{{\"ok\":false,\"error\":{}}}", GridVal::Str(format!("cold_open:{e}")).to_json());
            write_simple_json(writer, "500 Internal Server Error", &msg);
            return;
        }
    };
    let resp_json = match fab.call_grid("BR12_FIND", "research-with-context", &[GridVal::Str(input), GridVal::map(ctx_map)]) {
        Ok(GridVal::Map(out_m)) => {
            let mut m = (*out_m).clone();
            let tot = t0.elapsed().as_millis() as i64;
            m.insert("elapsed_ms".into(), GridVal::Int(tot));
            m.insert("stt_ms".into(), GridVal::Int(stt_ms));
            m.insert("zero_python".into(), GridVal::Bool(true));
            m.insert("zero_chrome".into(), GridVal::Bool(true));
            GridVal::map(m).to_json()
        }
        Ok(v) => v.to_json(),
        Err(e) => format!("{{\"ok\":false,\"error\":{}}}", GridVal::Str(e).to_json()),
    };
    write_simple_json(writer, "200 OK", &resp_json);
}
fn read_bounded_line<R: Read>(reader: &mut BufReader<R>, max_bytes: usize) -> Option<String> {
    let mut buf = Vec::new();
    let mut total = 0usize;
    loop {
        let avail = match reader.fill_buf() {
            Ok(b) if b.is_empty() => break,
            Ok(b) => b,
            Err(_) => return None,
        };
        if let Some(pos) = avail.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if total + take > max_bytes { return None; }
            buf.extend_from_slice(&avail[..take]);
            reader.consume(take);
            break;
        } else {
            let take = avail.len();
            if total + take > max_bytes { return None; }
            buf.extend_from_slice(avail);
            reader.consume(take);
            total += take;
        }
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}
fn parse_http_request<R: Read>(reader: &mut BufReader<R>, transport: &str) -> Option<BTreeMap<String, GridVal>> {
    let req_line = read_bounded_line(reader, 8192)?;
    if req_line.trim().is_empty() { return None; }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    let method = parts.first().copied().unwrap_or("GET");
    let raw_path = parts.get(1).copied().unwrap_or("/");
    let (path, qs) = raw_path.split_once('?').unwrap_or((raw_path, ""));
    let mut params_map = BTreeMap::new();
    for pair in qs.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if !k.is_empty() {
                params_map.insert(percent_decode(k), GridVal::Str(percent_decode(v)));
            }
        }
    }
    let mut content_len = 0usize;
    let mut total_hdr = 0usize;
    let mut headers_map = BTreeMap::new();
    for _ in 0..64 {
        let h = read_bounded_line(reader, 8192)?;
        total_hdr += h.len();
        if total_hdr > 65536 { return None; }
        if h.trim().is_empty() { break; }
        if let Some((k, v)) = h.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim().to_string();
            if kl == "content-length" {
                content_len = vt.parse().unwrap_or(0).min(4_194_304);
            }
            headers_map.insert(kl, GridVal::Str(vt));
        }
    }
    let mut body_buf = vec![0u8; content_len];
    if content_len > 0 { let _ = reader.read_exact(&mut body_buf); }
    let body = String::from_utf8_lossy(&body_buf).to_string();
    let mut req = BTreeMap::new();
    req.insert("method".into(), GridVal::Str(method.to_string()));
    req.insert("path".into(), GridVal::Str(path.to_string()));
    req.insert("query".into(), GridVal::Str(qs.to_string()));
    req.insert("params".into(), GridVal::map(params_map));
    req.insert("body".into(), GridVal::Str(body));
    req.insert("headers".into(), GridVal::map(headers_map));
    req.insert("transport".into(), GridVal::Str(transport.to_string()));
    Some(req)
}
fn eval_http_request(req: BTreeMap<String, GridVal>, fab: &mut GridFabric) -> PreparedHttpResp {
    let head_only = req.get("method").map(|v| v.as_str_owned() == "HEAD").unwrap_or(false);
    let req_path = req.get("path").map(|v| v.as_str_owned()).unwrap_or_default();
    if (req.get("method").map(|v| v.as_str_owned()).as_deref() == Some("GET") || head_only)
        && (req_path == "/api/security/sandbox" || req_path == "/app/api/security/sandbox")
    {
        let body = if head_only { String::new() } else { crate::sandbox::sandbox_status_json() };
        return PreparedHttpResp::Standard {
            status: 200,
            headers: "Content-Type: application/json\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n".into(),
            body,
        };
    }
    if (req.get("method").map(|v| v.as_str_owned()).as_deref() == Some("GET") || head_only)
        && (req_path == "/api/hw/probe" || req_path == "/app/api/hw/probe")
    {
        let body = if head_only { String::new() } else { crate::vt_abi::hw_probe_json() };
        return PreparedHttpResp::Standard {
            status: 200,
            headers: "Content-Type: application/json\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n".into(),
            body,
        };
    }
    let range_hdr = match req.get("headers") {
        Some(GridVal::Map(hm)) => hm.get("range").map(|v| v.as_str_owned()),
        _ => None,
    };
    match fab.call_grid("WB12", "handle-http", &[GridVal::map(req)]) {
        Ok(GridVal::Map(m)) => {
            if let Some(GridVal::Map(pp)) = m.get("pack_public") {
                let bytes = fab.pack_fabric_public();
                let ct_c = clean_hdr_val(&pp.get("content_type").map(|v| v.as_str_owned()).unwrap_or_default(), 80);
                let ct = if ct_c.is_empty() { "application/octet-stream".into() } else { ct_c };
                let cc_c = clean_hdr_val(&pp.get("cache_control").map(|v| v.as_str_owned()).unwrap_or_default(), 64);
                let cc = if cc_c.is_empty() { "no-cache".into() } else { cc_c };
                return PreparedHttpResp::PackPublic { bytes, ct, cc };
            }
            if let Some(GridVal::Map(lf)) = m.get("local_file") {
                let subdir = lf.get("subdir").map(|v| v.as_str_owned()).unwrap_or_default();
                let ok_sub = subdir.is_empty() || subdir == "studio_out" || subdir == "voice_profiles";
                let fname = lf.get("file").map(|v| v.as_str_owned()).unwrap_or_default();
                let ok_name = !fname.is_empty()
                    && fname.len() <= 64
                    && !fname.starts_with('.')
                    && !fname.contains("..")
                    && !fname.to_ascii_lowercase().contains("secret")
                    && fname.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
                if !ok_name || !ok_sub {
                    return PreparedHttpResp::Standard {
                        status: 403,
                        headers: "Content-Type: application/json\r\nCache-Control: no-store\r\n".into(),
                        body: "{\"ok\":false,\"error\":\"invalid_local_file\"}".into(),
                    };
                }
                let base_dir = fab.cold_path.as_deref().and_then(|p| p.parent()).unwrap_or_else(|| Path::new("."));
                let mut full_path = if base_dir.as_os_str().is_empty() { PathBuf::new() } else { base_dir.to_path_buf() };
                if subdir == "studio_out" || subdir == "voice_profiles" {
                    full_path = full_path.join(&subdir);
                }
                full_path = full_path.join(&fname);
                let ct_c = clean_hdr_val(&lf.get("content_type").map(|v| v.as_str_owned()).unwrap_or_default(), 80);
                let ct = if ct_c.is_empty() { "application/octet-stream".into() } else { ct_c };
                let cc_c = clean_hdr_val(&lf.get("cache_control").map(|v| v.as_str_owned()).unwrap_or_default(), 64);
                let cc = if cc_c.is_empty() { "no-cache".into() } else { cc_c };
                return PreparedHttpResp::LocalFile { full_path, ct, cc, range: range_hdr, head_only };
            }
            if let Some(GridVal::Map(sp)) = m.get("stream_proxy") {
                return PreparedHttpResp::StreamProxy((**sp).clone());
            }
            if let Some(GridVal::Map(vc)) = m.get("voice_clone") {
                let mut vc_map = (**vc).clone();
                if let Some(ref cp) = fab.cold_path {
                    vc_map.entry("cold_path".into()).or_insert_with(|| GridVal::Str(cp.to_string_lossy().to_string()));
                }
                return PreparedHttpResp::VoiceClone(vc_map);
            }
            if let Some(GridVal::Map(vp)) = m.get("voice_profile") {
                let mut vp_map = (**vp).clone();
                if let Some(ref cp) = fab.cold_path {
                    vp_map.entry("cold_path".into()).or_insert_with(|| GridVal::Str(cp.to_string_lossy().to_string()));
                }
                return PreparedHttpResp::VoiceProfile(vp_map);
            }
            if let Some(GridVal::Map(rm)) = m.get("k12_research") {
                let mut r_map = (**rm).clone();
                if let Some(ref cp) = fab.cold_path {
                    r_map.entry("cold_path".into()).or_insert_with(|| GridVal::Str(cp.to_string_lossy().to_string()));
                }
                return PreparedHttpResp::Research(r_map);
            }
            if let Some(GridVal::Map(lm)) = m.get("k12_llm") {
                return PreparedHttpResp::LlmGen((**lm).clone());
            }
            if let Some(GridVal::Map(pg)) = m.get("page_proxy") {
                return PreparedHttpResp::PageProxy((**pg).clone());
            }
            if let Some(GridVal::Map(sa)) = m.get("k12_audio") {
                if RENDER_ACTIVE.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
                    return PreparedHttpResp::StudioRender(StudioRenderJob {
                        _guard: None,
                        result: Err((503, "{\"ok\":false,\"error\":\"render_busy\"}".into())),
                    });
                }
                let body = sa.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
                let cp = fab.cold_path.clone();
                return PreparedHttpResp::StudioRender(StudioRenderJob {
                    _guard: Some(RenderGuard),
                    result: Ok((body, false, true, cp)),
                });
            }
            if let Some(GridVal::Map(pp)) = m.get("k12_preview_png") {
                let svg = pp.get("svg").map(|v| v.as_str_owned()).unwrap_or_default();
                return PreparedHttpResp::PreviewPng(svg);
            }
            if let Some(GridVal::Map(sr)) = m.get("k12_render") {
                if RENDER_ACTIVE.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
                    return PreparedHttpResp::StudioRender(StudioRenderJob {
                        _guard: None,
                        result: Err((503, "{\"ok\":false,\"error\":\"render_busy\"}".into())),
                    });
                }
                let body = sr.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
                let draft = crate::vm::json_parse(&body)
                    .ok()
                    .and_then(|v| match v { GridVal::Map(pm) => pm.get("draft").map(|d| d.as_bool()), _ => None })
                    .unwrap_or(false);
                let cp = fab.cold_path.clone();
                return PreparedHttpResp::StudioRender(StudioRenderJob {
                    _guard: Some(RenderGuard),
                    result: Ok((body, draft, false, cp)),
                });
            }
            let status = m.get("status").map(|v| v.as_i64()).unwrap_or(200);
            let body = m.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
            let mut hs = Vec::new();
            if let Some(GridVal::Map(hm)) = m.get("headers") {
                for (k, v) in hm.iter() { hs.push(format!("{k}: {}\r\n", v.as_str_owned())); }
            }
            PreparedHttpResp::Standard { status, headers: hs.join(""), body }
        }
        Ok(v) => PreparedHttpResp::Standard { status: 200, headers: "Content-Type: application/json\r\n".into(), body: v.to_json() },
        Err(e) => PreparedHttpResp::Standard { status: 500, headers: "Content-Type: text/plain\r\n".into(), body: e },
    }
}
fn write_prepared_standard<W: Write>(writer: &mut W, status: i64, headers: &str, body: &str) {
    let reason = http_reason(status);
    let head = format!("HTTP/1.1 {status} {reason}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = writer.write_all(head.as_bytes());
    let _ = writer.write_all(body.as_bytes());
    let _ = writer.flush();
}
fn parse_byte_range(hdr: &str, total: u64) -> Option<Result<(u64, u64), ()>> {
    let t = hdr.trim();
    if t.len() <= 6 || !t[..6].eq_ignore_ascii_case("bytes=") { return None; }
    let spec = t[6..].split(',').next()?.trim();
    let (start_s, end_s) = spec.split_once('-')?;
    let start_s = start_s.trim();
    let end_s = end_s.trim();
    if start_s.is_empty() {
        let n = end_s.parse::<u64>().ok()?;
        if n == 0 || total == 0 { return Some(Err(())); }
        let take = n.min(total);
        Some(Ok((total - take, total - 1)))
    } else if end_s.is_empty() {
        let s = start_s.parse::<u64>().ok()?;
        if s >= total { return Some(Err(())); }
        Some(Ok((s, total - 1)))
    } else {
        let s = start_s.parse::<u64>().ok()?;
        let e = end_s.parse::<u64>().ok()?;
        if s >= total || s > e { return Some(Err(())); }
        Some(Ok((s, e.min(total - 1))))
    }
}
fn write_local_file<W: Write>(writer: &mut W, full_path: &Path, ct: &str, cc: &str, range: Option<&str>, head_only: bool) {
    let mut file = match fs::File::open(full_path) {
        Ok(f) => f,
        Err(_) => {
            write_simple_json(writer, "404 Not Found", "{\"ok\":false,\"error\":\"file_not_found\"}");
            return;
        }
    };
    let total = match file.metadata() {
        Ok(m) if m.is_file() => m.len(),
        _ => {
            write_simple_json(writer, "404 Not Found", "{\"ok\":false,\"error\":\"file_not_found\"}");
            return;
        }
    };
    if let Some(rg) = range {
        if let Some(parsed) = parse_byte_range(rg, total) {
            match parsed {
                Err(()) => {
                    let head = format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nAccept-Ranges: bytes\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = writer.write_all(head.as_bytes());
                    let _ = writer.flush();
                    return;
                }
                Ok((s, e)) => {
                    let len = e - s + 1;
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: {ct}\r\nContent-Length: {len}\r\nContent-Range: bytes {s}-{e}/{total}\r\nAccept-Ranges: bytes\r\nCache-Control: {cc}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
                    );
                    if writer.write_all(head.as_bytes()).is_ok() && !head_only {
                        if file.seek(SeekFrom::Start(s)).is_ok() {
                            let _ = std::io::copy(&mut file.take(len), writer);
                        }
                    }
                    let _ = writer.flush();
                    return;
                }
            }
        }
    }
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nCache-Control: {cc}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
    );
    if writer.write_all(head.as_bytes()).is_ok() && !head_only {
        let _ = std::io::copy(&mut file, writer);
    }
    let _ = writer.flush();
}
pub fn handle_http_io<R: Read, W: Write>(reader: &mut BufReader<R>, writer: &mut W, fab: &mut GridFabric, transport: &str) -> bool {
    let Some(req) = parse_http_request(reader, transport) else { return false; };
    match eval_http_request(req, fab) {
        PreparedHttpResp::PackPublic { bytes, ct, cc } => {
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nCache-Control: {cc}\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", bytes.len());
            let _ = writer.write_all(head.as_bytes());
            let _ = writer.write_all(&bytes);
            let _ = writer.flush();
            true
        }
        PreparedHttpResp::LocalFile { full_path, ct, cc, range, head_only } => {
            write_local_file(writer, &full_path, &ct, &cc, range.as_deref(), head_only);
            true
        }
        PreparedHttpResp::StreamProxy(sp) => {
            handle_stream_proxy(&sp, writer, Some(fab));
            true
        }
        PreparedHttpResp::VoiceClone(vc) => {
            handle_voice_clone(&vc, writer, None);
            true
        }
        PreparedHttpResp::VoiceProfile(vp) => {
            handle_voice_profile(&vp, writer);
            true
        }
        PreparedHttpResp::Research(rm) => {
            handle_research(&rm, writer, None);
            true
        }
        PreparedHttpResp::LlmGen(lm) => {
            handle_llm_gen(&lm, writer, None);
            true
        }
        PreparedHttpResp::PageProxy(pg) => {
            handle_page_proxy(&pg, writer, None);
            true
        }
        PreparedHttpResp::StudioRender(sr) => {
            handle_studio_render(sr, writer);
            true
        }
        PreparedHttpResp::PreviewPng(svg) => {
            handle_preview_png(svg, writer);
            true
        }
        PreparedHttpResp::Standard { status, headers, body } => {
            write_prepared_standard(writer, status, &headers, &body);
            true
        }
    }
}
fn host_http_fetch_err(url: &str, driver: &str, err: &str) -> GridVal {
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(false));
    m.insert("url".into(), GridVal::Str(url.to_string()));
    m.insert("driver".into(), GridVal::Str(driver.to_string()));
    m.insert("error".into(), GridVal::Str(err.to_string()));
    GridVal::map(m)
}
fn extract_fetch_host_port(url: &str) -> Option<(String, u16)> {
    let lower = url.to_ascii_lowercase();
    let (def_port, rest) = if let Some(r) = lower.strip_prefix("https://") {
        (443u16, r)
    } else if let Some(r) = lower.strip_prefix("http://") {
        (80u16, r)
    } else {
        return None;
    };
    let end = rest.find(|c| matches!(c, '/' | '?' | '#')).unwrap_or(rest.len());
    let auth = &rest[..end];
    let host_port = auth.rsplit('@').next().unwrap_or(auth);
    let (host, port_s) = if host_port.starts_with('[') {
        let br = host_port.find(']')?;
        let after = &host_port[br + 1..];
        let ps = after.strip_prefix(':');
        (&host_port[..=br], ps)
    } else if let Some((h, p)) = host_port.split_once(':') {
        (h, Some(p))
    } else {
        (host_port, None)
    };
    if host.is_empty() { return None; }
    let port = match port_s {
        Some(ps) if !ps.is_empty() => ps.parse::<u16>().ok()?,
        _ => def_port,
    };
    Some((host.to_string(), port))
}
fn extract_fetch_host(url: &str) -> Option<String> {
    extract_fetch_host_port(url).map(|(h, _)| h)
}
fn resolve_safe_ip(host: &str, port: u16, allow_local: bool) -> Result<std::net::IpAddr, &'static str> {
    let bare = host.trim_matches(|c| c == '[' || c == ']').trim_end_matches('.');
    if bare == "metadata.google.internal" || bare == "0.0.0.0" {
        return Err("blocked_ssrf_host");
    }
    if bare.starts_with("169.254.") || bare.starts_with("10.") || bare.starts_with("192.168.") || is_rfc1918_172(bare) {
        return Err("blocked_ssrf_host");
    }
    let is_loopback = bare == "localhost" || bare.ends_with(".localhost") || bare.starts_with("127.") || bare == "::1";
    if is_loopback && !allow_local {
        return Err("blocked_ssrf_host");
    }
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        if is_blocked_ip(ip, allow_local) { return Err("blocked_ssrf_host"); }
        return Ok(ip);
    }
    use std::net::ToSocketAddrs;
    let mut picked: Option<std::net::IpAddr> = None;
    let addrs = (bare, port).to_socket_addrs().map_err(|_| "dns_resolve_failed")?;
    for sa in addrs {
        if is_blocked_ip(sa.ip(), allow_local) { return Err("blocked_ssrf_host"); }
        if picked.is_none() { picked = Some(sa.ip()); }
    }
    picked.ok_or("dns_resolve_failed")
}
fn resolve_redirect_url(base: &str, loc: &str) -> Option<String> {
    let l = loc.trim();
    if l.is_empty() || l.contains(['\r', '\n', '\0']) { return None; }
    let low = l.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        return Some(l.to_string());
    }
    if low.contains("://") || low.starts_with("javascript:") || low.starts_with("data:") || low.starts_with("file:") {
        return None;
    }
    let (scheme, after_scheme) = if let Some(r) = base.strip_prefix("https://") {
        ("https:", r)
    } else if let Some(r) = base.strip_prefix("http://") {
        ("http:", r)
    } else {
        return None;
    };
    if l.starts_with("//") {
        return Some(format!("{scheme}{l}"));
    }
    let path_start = after_scheme.find(|c| matches!(c, '/' | '?' | '#')).unwrap_or(after_scheme.len());
    let origin = format!("{scheme}//{}", &after_scheme[..path_start]);
    if l.starts_with('/') {
        return Some(format!("{origin}{l}"));
    }
    let base_path = &after_scheme[path_start..];
    let base_dir = base_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    Some(format!("{origin}{base_dir}/{l}"))
}
fn parse_first_status_and_location(raw: &[u8]) -> (u16, Option<String>) {
    let mut rem = raw;
    let mut last_code = 0u16;
    let mut last_loc = None;
    while rem.starts_with(b"HTTP/") {
        let sep_crlf = find_subseq(rem, b"\r\n\r\n").map(|p| (p, 4usize));
        let sep_lf = find_subseq(rem, b"\n\n").map(|p| (p, 2usize));
        let sep = match (sep_crlf, sep_lf) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (a, b) => a.or(b),
        };
        let Some((pos, slen)) = sep else { break; };
        let hdr_str = String::from_utf8_lossy(&rem[..pos]);
        let mut lines = hdr_str.lines();
        let code = lines.next().and_then(|l| l.split_whitespace().nth(1)).and_then(|c| c.parse::<u16>().ok()).unwrap_or(0);
        if code == 100 {
            rem = &rem[pos + slen..];
            continue;
        }
        last_code = code;
        last_loc = None;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("location") {
                    last_loc = Some(v.trim().to_string());
                }
            }
        }
        break;
    }
    (last_code, last_loc)
}
fn parse_url_path_query(url: &str) -> String {
    let after = url.find("://").map(|i| &url[i + 3..]).unwrap_or(url);
    match after.find('/') {
        Some(i) => {
            let pq = &after[i..];
            pq.find('#').map(|h| &pq[..h]).unwrap_or(pq).to_string()
        }
        None => match after.find('?') {
            Some(i) => format!("/{}", after[i..].split('#').next().unwrap_or("")),
            None => "/".to_string(),
        },
    }
}
fn decode_chunked_body(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut pos = 0usize;
    while pos < raw.len() {
        let Some(rel) = raw[pos..].windows(2).position(|w| w == b"\r\n") else { break; };
        let line = std::str::from_utf8(&raw[pos..pos + rel]).unwrap_or("").split(';').next().unwrap_or("").trim();
        let Ok(sz) = usize::from_str_radix(line, 16) else { break; };
        pos += rel + 2;
        if sz == 0 { break; }
        let end = pos.saturating_add(sz).min(raw.len());
        out.extend_from_slice(&raw[pos..end]);
        pos = end;
        if raw.get(pos..pos + 2) == Some(b"\r\n") { pos += 2; }
    }
    out
}
fn normalize_http_raw_response(mut resp: Vec<u8>) -> Vec<u8> {
    if let Some(hdr_end) = resp.windows(4).position(|w| w == b"\r\n\r\n") {
        let hdrs = String::from_utf8_lossy(&resp[..hdr_end]).to_ascii_lowercase();
        if hdrs.contains("transfer-encoding:") && hdrs.contains("chunked") {
            let decoded = decode_chunked_body(&resp[hdr_end + 4..]);
            resp.truncate(hdr_end + 4);
            resp.extend_from_slice(&decoded);
        }
    }
    resp
}
#[allow(clippy::too_many_arguments)]
fn build_http11_request(url: &str, host: &str, port: u16, ua: &str, extra_hdrs: &[&str], post_body: Option<&str>) -> Vec<u8> {
    let pq = parse_url_path_query(url);
    let default_port = if url.to_ascii_lowercase().starts_with("https://") { 443 } else { 80 };
    let host_hdr = if port == default_port { host.to_string() } else { format!("{host}:{port}") };
    let method = if post_body.is_some() { "POST" } else { "GET" };
    let mut req = format!(
        "{method} {pq} HTTP/1.1\r\nHost: {host_hdr}\r\nUser-Agent: {ua}\r\nAccept: */*\r\nConnection: close\r\n"
    );
    for h in extra_hdrs {
        if !h.contains(['\r', '\n']) {
            req.push_str(h);
            req.push_str("\r\n");
        }
    }
    if let Some(b) = post_body {
        req.push_str("Content-Type: application/json\r\nContent-Length: ");
        req.push_str(&b.len().to_string());
        req.push_str("\r\n\r\n");
        req.push_str(b);
    } else {
        req.push_str("\r\n");
    }
    req.into_bytes()
}
#[allow(clippy::too_many_arguments)]
fn fetch_http_tcp_native(
    url: &str,
    ip: std::net::IpAddr,
    host: &str,
    port: u16,
    max_time_s: u64,
    max_bytes: usize,
    ua: &str,
    extra_hdrs: &[&str],
    post_body: Option<&str>,
) -> Result<Vec<u8>, String> {
    let to = Duration::from_secs(max_time_s.max(2).min(30));
    let sa = std::net::SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&sa, to).map_err(|e| format!("tcp_connect:{e}"))?;
    let _ = stream.set_read_timeout(Some(to));
    let _ = stream.set_write_timeout(Some(to));
    let req = build_http11_request(url, host, port, ua, extra_hdrs, post_body);
    stream.write_all(&req).map_err(|e| format!("tcp_write:{e}"))?;
    let mut buf = Vec::new();
    let cap = max_bytes.saturating_add(16384);
    stream.take(cap as u64).read_to_end(&mut buf).map_err(|e| format!("tcp_read:{e}"))?;
    if buf.is_empty() { return Err("empty_response".into()); }
    Ok(normalize_http_raw_response(buf))
}
#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn fetch_https_openssl_native(
    url: &str,
    ip: std::net::IpAddr,
    host: &str,
    port: u16,
    max_time_s: u64,
    max_bytes: usize,
    ua: &str,
    extra_hdrs: &[&str],
    post_body: Option<&str>,
) -> Option<Result<Vec<u8>, String>> {
    use std::ffi::{c_char, c_int, c_long, c_void, CString};
    use std::os::unix::io::AsRawFd;
    extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    type FnMethod = unsafe extern "C" fn() -> *const c_void;
    type FnCtxNew = unsafe extern "C" fn(*const c_void) -> *mut c_void;
    type FnCtxFree = unsafe extern "C" fn(*mut c_void);
    type FnCtxDefVerify = unsafe extern "C" fn(*mut c_void) -> c_int;
    type FnCtxSetVerify = unsafe extern "C" fn(*mut c_void, c_int, *const c_void);
    type FnSslNew = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
    type FnSslFree = unsafe extern "C" fn(*mut c_void);
    type FnSslSetFd = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
    type FnSslCtrl = unsafe extern "C" fn(*mut c_void, c_int, c_long, *mut c_void) -> c_long;
    type FnSslConnect = unsafe extern "C" fn(*mut c_void) -> c_int;
    type FnSslWrite = unsafe extern "C" fn(*mut c_void, *const c_void, c_int) -> c_int;
    type FnSslRead = unsafe extern "C" fn(*mut c_void, *mut c_void, c_int) -> c_int;
    type FnSslShutdown = unsafe extern "C" fn(*mut c_void) -> c_int;
    struct Ossl {
        tls_client_method: FnMethod,
        ctx_new: FnCtxNew,
        ctx_free: FnCtxFree,
        ctx_default_verify: FnCtxDefVerify,
        ctx_set_verify: FnCtxSetVerify,
        ssl_new: FnSslNew,
        ssl_free: FnSslFree,
        ssl_set_fd: FnSslSetFd,
        ssl_ctrl: FnSslCtrl,
        ssl_connect: FnSslConnect,
        ssl_write: FnSslWrite,
        ssl_read: FnSslRead,
        ssl_shutdown: FnSslShutdown,
    }
    static OSSL: OnceLock<Option<Ossl>> = OnceLock::new();
    let api = OSSL.get_or_init(|| unsafe {
        let mut h = std::ptr::null_mut();
        for name in [c"libssl.so.3", c"libssl.so.1.1", c"libssl.so"] {
            h = dlopen(name.as_ptr(), 2);
            if !h.is_null() { break; }
        }
        if h.is_null() { return None; }
        macro_rules! sym {
            ($s:literal, $t:ty) => {{
                let p = dlsym(h, concat!($s, "\0").as_ptr() as *const c_char);
                if p.is_null() { return None; }
                std::mem::transmute::<*mut c_void, $t>(p)
            }};
        }
        Some(Ossl {
            tls_client_method: sym!("TLS_client_method", FnMethod),
            ctx_new: sym!("SSL_CTX_new", FnCtxNew),
            ctx_free: sym!("SSL_CTX_free", FnCtxFree),
            ctx_default_verify: sym!("SSL_CTX_set_default_verify_paths", FnCtxDefVerify),
            ctx_set_verify: sym!("SSL_CTX_set_verify", FnCtxSetVerify),
            ssl_new: sym!("SSL_new", FnSslNew),
            ssl_free: sym!("SSL_free", FnSslFree),
            ssl_set_fd: sym!("SSL_set_fd", FnSslSetFd),
            ssl_ctrl: sym!("SSL_ctrl", FnSslCtrl),
            ssl_connect: sym!("SSL_connect", FnSslConnect),
            ssl_write: sym!("SSL_write", FnSslWrite),
            ssl_read: sym!("SSL_read", FnSslRead),
            ssl_shutdown: sym!("SSL_shutdown", FnSslShutdown),
        })
    }).as_ref()?;
    let to = Duration::from_secs(max_time_s.max(2).min(30));
    let sa = std::net::SocketAddr::new(ip, port);
    let stream = match TcpStream::connect_timeout(&sa, to) {
        Ok(s) => s,
        Err(e) => return Some(Err(format!("tls_tcp:{e}"))),
    };
    let _ = stream.set_read_timeout(Some(to));
    let _ = stream.set_write_timeout(Some(to));
    let bare = host.trim_matches(|c| c == '[' || c == ']');
    let Ok(host_c) = CString::new(bare) else { return Some(Err("invalid_host".into())); };
    let req = build_http11_request(url, host, port, ua, extra_hdrs, post_body);
    let cap = max_bytes.saturating_add(16384);
    unsafe {
        let ctx = (api.ctx_new)((api.tls_client_method)());
        if ctx.is_null() { return Some(Err("ssl_ctx_null".into())); }
        let _ = (api.ctx_default_verify)(ctx);
        (api.ctx_set_verify)(ctx, 1, std::ptr::null()); // SSL_VERIFY_PEER
        let ssl = (api.ssl_new)(ctx);
        if ssl.is_null() {
            (api.ctx_free)(ctx);
            return Some(Err("ssl_null".into()));
        }
        (api.ssl_set_fd)(ssl, stream.as_raw_fd());
        (api.ssl_ctrl)(ssl, 55, 0, host_c.as_ptr() as *mut c_void); // SSL_CTRL_SET_TLSEXT_HOSTNAME
        if (api.ssl_connect)(ssl) != 1 {
            (api.ssl_free)(ssl);
            (api.ctx_free)(ctx);
            return Some(Err("ssl_connect_fail".into()));
        }
        let mut sent = 0usize;
        while sent < req.len() {
            let n = (api.ssl_write)(ssl, req[sent..].as_ptr() as *const c_void, (req.len() - sent) as c_int);
            if n <= 0 {
                (api.ssl_shutdown)(ssl);
                (api.ssl_free)(ssl);
                (api.ctx_free)(ctx);
                return Some(Err("ssl_write_fail".into()));
            }
            sent += n as usize;
        }
        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        while out.len() < cap {
            let n = (api.ssl_read)(ssl, chunk.as_mut_ptr() as *mut c_void, chunk.len() as c_int);
            if n <= 0 { break; }
            out.extend_from_slice(&chunk[..n as usize]);
        }
        (api.ssl_shutdown)(ssl);
        (api.ssl_free)(ssl);
        (api.ctx_free)(ctx);
        if out.is_empty() { return Some(Err("ssl_empty_resp".into())); }
        Some(Ok(normalize_http_raw_response(out)))
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn curl_fetch_checked(
    start_url: &str,
    mut post_body: Option<&str>,
    ua: &str,
    extra_hdrs: &[&str],
    proto: &str,
    ipv4: bool,
    max_time: &str,
    max_bytes: &str,
    allow_local: bool,
    mut fab: Option<&mut GridFabric>,
) -> Result<(String, Vec<u8>), String> {
    let mt_s: u64 = max_time.parse().unwrap_or(15);
    let mb_n: usize = max_bytes.parse().unwrap_or(2_097_152);
    let mut cur = start_url.trim().to_string();
    for _hop in 0..=5 {
        if cur.is_empty() || cur.len() > 4096 || cur.starts_with('-') || cur.contains(['\r', '\n', '\0']) {
            return Err("invalid_url".into());
        }
        let is_https = cur.to_ascii_lowercase().starts_with("https://");
        let is_http = cur.to_ascii_lowercase().starts_with("http://");
        if proto == "=https" && !is_https {
            return Err("invalid_scheme".into());
        }
        let Some((host, port)) = extract_fetch_host_port(&cur) else {
            return Err("invalid_scheme".into());
        };
        let ip = resolve_safe_ip(&host, port, allow_local).map_err(|e| e.to_string())?;
        if fab.as_deref_mut().map(|f| query_grid_fetch_policy(f, &host).blocked).unwrap_or(false) {
            return Err("blocked_private_domain".into());
        }
        let raw_resp = if is_http {
            fetch_http_tcp_native(&cur, ip, &host, port, mt_s, mb_n, ua, extra_hdrs, post_body)?
        } else {
            #[cfg(target_os = "linux")]
            let native_tls = fetch_https_openssl_native(&cur, ip, &host, port, mt_s, mb_n, ua, extra_hdrs, post_body);
            #[cfg(not(target_os = "linux"))]
            let native_tls: Option<Result<Vec<u8>, String>> = None;
            if let Some(res) = native_tls {
                res?
            } else {
                let mut cmd = std::process::Command::new("curl");
                if ipv4 { cmd.arg("-4"); }
                let bare = host.trim_matches(|c| c == '[' || c == ']');
                if bare.parse::<std::net::IpAddr>().is_err() {
                    cmd.args(["--resolve", &format!("{bare}:{port}:{ip}")]);
                }
                cmd.args([
                    "-sS", "-i",
                    "--max-time", max_time,
                    "--max-filesize", max_bytes,
                    "--proto", proto,
                    "-A", ua,
                ]);
                for h in extra_hdrs {
                    cmd.args(["-H", h]);
                }
                if let Some(b) = post_body {
                    cmd.args(["-X", "POST", "-H", "Content-Type: application/json", "-d", b]);
                }
                let out = cmd.args(["--", &cur]).output().map_err(|e| format!("spawn_err:{e}"))?;
                if !out.status.success() {
                    let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    return Err(if err_txt.is_empty() { format!("exit_{}", out.status.code().unwrap_or(-1)) } else { err_txt.chars().take(180).collect() });
                }
                out.stdout
            }
        };
        let (code, loc_opt) = parse_first_status_and_location(&raw_resp);
        if matches!(code, 301 | 302 | 303 | 307 | 308) {
            let Some(loc) = loc_opt else { return Err("bad_redirect".into()); };
            let Some(next) = resolve_redirect_url(&cur, &loc) else { return Err("invalid_scheme".into()); };
            if matches!(code, 301 | 302 | 303) { post_body = None; }
            cur = next;
            continue;
        }
        if code >= 400 || code == 0 {
            return Err(format!("http_{code}"));
        }
        return Ok((cur, raw_resp));
    }
    Err("too_many_redirects".into())
}
fn is_rfc1918_172(host: &str) -> bool {
    let mut parts = host.split('.');
    if parts.next() != Some("172") { return false; }
    match parts.next().and_then(|s| s.parse::<u8>().ok()) {
        Some(n) => (16..=31).contains(&n),
        None => false,
    }
}
fn http_reason(code: i64) -> &'static str {
    match code {
        200 => "OK",
        206 => "Partial Content",
        302 => "Found",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        426 => "Upgrade Required",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "OK",
    }
}
fn is_blocked_ip(ip: std::net::IpAddr, allow_local: bool) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            let always = v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_link_local()
                || o[0] == 10
                || (o[0] == 172 && (16..=31).contains(&o[1]))
                || (o[0] == 192 && o[1] == 168)
                || (o[0] == 100 && (64..=127).contains(&o[1]));
            always || (v4.is_loopback() && !allow_local)
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_blocked_ip(std::net::IpAddr::V4(v4), allow_local);
            }
            let seg = v6.segments();
            let ula = (seg[0] & 0xfe00) == 0xfc00;
            let ll = (seg[0] & 0xffc0) == 0xfe80;
            let always = v6.is_unspecified() || v6.is_multicast() || ula || ll;
            always || (v6.is_loopback() && !allow_local)
        }
    }
}
pub(crate) fn is_ssrf_ip_host(host: &str, allow_local: bool) -> Option<&'static str> {
    let bare = host.trim_matches(|c| c == '[' || c == ']').trim_end_matches('.');
    if bare == "metadata.google.internal"
        || bare == "0.0.0.0"
        || bare.starts_with("169.254.")
        || bare.starts_with("10.")
        || bare.starts_with("192.168.")
        || is_rfc1918_172(bare)
    {
        return Some("blocked_ssrf_host");
    }
    let is_loopback = bare == "localhost"
        || bare.ends_with(".localhost")
        || bare.starts_with("127.")
        || bare == "::1";
    if is_loopback && !allow_local {
        return Some("blocked_ssrf_host");
    }
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        if is_blocked_ip(ip, allow_local) {
            return Some("blocked_ssrf_host");
        }
        return None;
    }
    if !allow_local {
        use std::net::ToSocketAddrs;
        if let Ok(addrs) = (bare, 80u16).to_socket_addrs() {
            for sa in addrs {
                if is_blocked_ip(sa.ip(), false) {
                    return Some("blocked_ssrf_host");
                }
            }
        }
    }
    None
}
fn find_subseq(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() { return None; }
    hay.windows(needle.len()).position(|w| w == needle)
}
fn rfind_subseq(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() { return None; }
    hay.windows(needle.len()).rposition(|w| w == needle)
}
pub fn parse_curl_http_output(raw: &[u8], orig_url: &str) -> (String, bool, String, Vec<u8>) {
    let marker = b"\n__K12_EFF_URL__";
    let (resp_bytes, eff_url) = if let Some(pos) = rfind_subseq(raw, marker) {
        let u = String::from_utf8_lossy(&raw[pos + marker.len()..]).trim().to_string();
        (&raw[..pos], if u.is_empty() { orig_url.to_string() } else { u })
    } else {
        (raw, orig_url.to_string())
    };
    let mut rem = resp_bytes;
    let mut last_hdrs: &[u8] = &[];
    while rem.starts_with(b"HTTP/") {
        let sep_crlf = find_subseq(rem, b"\r\n\r\n").map(|p| (p, 4usize));
        let sep_lf = find_subseq(rem, b"\n\n").map(|p| (p, 2usize));
        let sep = match (sep_crlf, sep_lf) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        if let Some((pos, slen)) = sep {
            last_hdrs = &rem[..pos];
            rem = &rem[pos + slen..];
        } else {
            break;
        }
    }
    let hdr_str = String::from_utf8_lossy(last_hdrs);
    let mut content_type = String::new();
    let mut frame_blocked = false;
    for line in hdr_str.lines() {
        let l = line.trim();
        let low = l.to_ascii_lowercase();
        if low.starts_with("content-type:") {
            content_type = l["content-type:".len()..].trim().to_string();
        } else if low.starts_with("x-frame-options:") {
            frame_blocked = true;
        } else if low.starts_with("content-security-policy:") {
            let val = &low["content-security-policy:".len()..];
            for dir in val.split(';') {
                let d = dir.trim();
                if d == "frame-ancestors" || d.starts_with("frame-ancestors ") || d.starts_with("frame-ancestors\t") {
                    let tokens: Vec<&str> = d["frame-ancestors".len()..].split_whitespace().collect();
                    if !tokens.iter().any(|t| *t == "*" || *t == "https:") {
                        frame_blocked = true;
                    }
                }
            }
        }
    }
    let ct_low = content_type.to_ascii_lowercase();
    let is_html = ct_low.contains("text/html") || ct_low.contains("application/xhtml");
    let embeddable = is_html && !frame_blocked && eff_url.to_ascii_lowercase().starts_with("https://");
    (eff_url, embeddable, content_type, rem.to_vec())
}
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => { out.push(b' '); i += 1; }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => { out.push(b); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}
pub struct FetchPolicy {
    pub blocked: bool,
    pub ipv4: bool,
    #[cfg_attr(not(test), allow(dead_code))]
    pub skip_range: bool,
    #[cfg_attr(not(test), allow(dead_code))]
    pub media_cdn: bool,
    pub ua: String,
}
impl Default for FetchPolicy {
    fn default() -> Self {
        Self { blocked: false, ipv4: false, skip_range: false, media_cdn: false, ua: "K12-Pure/1.0".into() }
    }
}
fn clean_hdr_val(s: &str, max_len: usize) -> String {
    s.chars().filter(|c| !matches!(c, '\r' | '\n' | '\0')).take(max_len).collect()
}
fn clean_range_val(r: &str) -> Option<String> {
    let s = r.trim();
    if s.starts_with("bytes=") && s.len() > 6 && s.len() <= 64
        && s[6..].bytes().all(|b| b.is_ascii_digit() || matches!(b, b'-' | b',' | b' '))
    { Some(s.to_string()) } else { None }
}
pub fn query_grid_fetch_policy(fab: &mut GridFabric, host: &str) -> FetchPolicy {
    match fab.call_grid("TL12", "fetch-policy", &[GridVal::Str(host.to_string())]) {
        Ok(GridVal::Map(m)) => {
            let ua = clean_hdr_val(&m.get("ua").map(|v| v.as_str_owned()).unwrap_or_default(), 96);
            FetchPolicy {
                blocked: m.get("blocked").map(|v| v.as_bool()).unwrap_or(false),
                ipv4: m.get("ipv4").map(|v| v.as_bool()).unwrap_or(false),
                skip_range: m.get("skip_range").map(|v| v.as_bool()).unwrap_or(false),
                media_cdn: m.get("media_cdn").map(|v| v.as_bool()).unwrap_or(false),
                ua: if ua.is_empty() { "K12-Pure/1.0".into() } else { ua },
            }
        }
        _ => FetchPolicy::default(),
    }
}
fn write_simple_json<W: Write>(writer: &mut W, status: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = writer.write_all(head.as_bytes());
    let _ = writer.write_all(body.as_bytes());
    let _ = writer.flush();
}
fn handle_stream_proxy<W: Write>(sp: &BTreeMap<String, GridVal>, writer: &mut W, mut fab: Option<&mut GridFabric>) {
    if crate::sandbox::is_sandboxed() {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_by_sandbox\"}");
        return;
    }
    let get_s = |k: &str| sp.get(k).map(|v| v.as_str_owned()).unwrap_or_default();
    let get_b = |k: &str| sp.get(k).map(|v| v.as_bool()).unwrap_or(false);
    let (mode, url) = (get_s("mode"), get_s("url"));
    let u = url.trim();
    let err_host = if mode == "asset" { "{\"ok\":false,\"error\":\"blocked_asset_host\"}" } else { "{\"ok\":false,\"error\":\"blocked_media_host\"}" };
    let valid = !u.is_empty() && u.len() <= 4096 && !u.starts_with('-') && !u.contains(['\r', '\n', '\0']);
    let Some(host) = (if valid { extract_fetch_host(u) } else { None }) else { write_simple_json(writer, "403 Forbidden", err_host); return; };
    if is_ssrf_ip_host(&host, false).is_some() { write_simple_json(writer, "403 Forbidden", err_host); return; }
    let proto = if get_s("proto") == "=https" { "=https" } else { "=http,https" };
    let (ipv4, ua_c) = (get_b("ipv4"), clean_hdr_val(&get_s("ua"), 96));
    let ua = if ua_c.is_empty() { "K12-Pure/1.0" } else { ua_c.as_str() };
    let max_time = sp.get("max_time").map(|v| v.as_i64()).unwrap_or(10).clamp(1, 60).to_string();
    let max_bytes = sp.get("max_bytes").map(|v| v.as_i64()).unwrap_or(2_097_152).clamp(1, 62_914_560) as usize;
    let max_bytes_s = max_bytes.to_string();
    let (check_ads, check_ct_list, block_html) = (get_b("check_ads"), get_b("check_ct_list"), get_b("block_html"));
    let cc_c = clean_hdr_val(&get_s("cache_control"), 64);
    let cache_ctrl = if cc_c.is_empty() { "no-store" } else { cc_c.as_str() };
    let native_s_ptr = NATIVE_STREAM_CB.load(Ordering::SeqCst);
    if !native_s_ptr.is_null() {
        let cb: NativeStreamCb = unsafe { std::mem::transmute(native_s_ptr) };
        let rg = clean_range_val(&get_s("range")).unwrap_or_default();
        let mut raw = Vec::<u8>::new();
        let rc = cb(
            u.as_ptr(), u.len(),
            ua.as_ptr(), ua.len(),
            rg.as_ptr(), rg.len(),
            max_bytes,
            vec_sink,
            (&mut raw as *mut Vec<u8>) as *mut c_void,
        );
        if rc != 0 || raw.is_empty() {
            write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"native_stream_failed\"}");
            return;
        }
        let sep = match (find_subseq(&raw, b"\n\n").map(|p| (p, 2usize)), find_subseq(&raw, b"\r\n\r\n").map(|p| (p, 4usize))) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (a, b) => a.or(b),
        };
        let Some((pos, slen)) = sep else {
            write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"bad_native_stream_frame\"}");
            return;
        };
        let hdr_txt = String::from_utf8_lossy(&raw[..pos]);
        let mut hlines = hdr_txt.lines();
        let code = hlines.next().unwrap_or("200").trim();
        let eff_url = hlines.next().unwrap_or(u).trim();
        let ct_raw = hlines.next().unwrap_or("").trim();
        let cr_raw = hlines.next().unwrap_or("").trim();
        let body = &raw[pos + slen..];
        let Some(eh) = extract_fetch_host(eff_url) else {
            write_simple_json(writer, "403 Forbidden", err_host);
            return;
        };
        if is_ssrf_ip_host(&eh, false).is_some() {
            write_simple_json(writer, "403 Forbidden", err_host);
            return;
        }
        if let Some(f) = fab.as_deref_mut() {
            if query_grid_fetch_policy(f, &eh).blocked {
                write_simple_json(writer, "403 Forbidden", err_host);
                return;
            }
            if check_ads && matches!(f.call_grid("BR12_AD", "is-ad-url", &[GridVal::Str(eff_url.to_string())]), Ok(GridVal::Bool(true))) {
                write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_ad_asset\"}");
                return;
            }
            if check_ct_list && !matches!(f.call_grid("TL12", "is-allowed-asset-ct", &[GridVal::Str(ct_raw.to_string())]), Ok(GridVal::Bool(true))) {
                write_simple_json(writer, "415 Unsupported Media Type", "{\"ok\":false,\"error\":\"blocked_asset_type\"}");
                return;
            }
        }
        let ct_base = clean_hdr_val(ct_raw.split(';').next().unwrap_or(""), 80).to_ascii_lowercase();
        if block_html && ct_base.contains("text/html") {
            write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"blocked_html_media\"}");
            return;
        }
        let default_ct = clean_hdr_val(&get_s("default_ct"), 64);
        let ct_out = if ct_base.is_empty() {
            if default_ct.is_empty() { "application/octet-stream" } else { default_ct.as_str() }
        } else {
            ct_base.as_str()
        };
        let status_line = if code == "206" { "206 Partial Content" } else { "200 OK" };
        let cap = body.len().min(max_bytes);
        let mut head = format!("HTTP/1.1 {status_line}\r\nContent-Type: {ct_out}\r\nContent-Length: {cap}\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nCache-Control: {cache_ctrl}\r\n");
        if !check_ct_list && !check_ads {
            head.push_str("Accept-Ranges: bytes\r\n");
            let cr_c = clean_hdr_val(cr_raw, 128);
            if !cr_c.is_empty() { head.push_str(&format!("Content-Range: {cr_c}\r\n")); }
            let disp = clean_hdr_val(&get_s("disposition"), 128);
            if !disp.is_empty() { head.push_str(&format!("Content-Disposition: {disp}\r\n")); }
        }
        head.push_str("Connection: close\r\n\r\n");
        let _ = writer.write_all(head.as_bytes());
        let _ = writer.write_all(&body[..cap]);
        let _ = writer.flush();
        return;
    }
    if check_ct_list || check_ads {
        let Some(f) = fab.as_deref_mut() else {
            write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"no_fabric\"}"); return;
        };
        let (eff_url, raw_bytes) = match curl_fetch_checked(u, None, ua, &[], proto, ipv4, &max_time, &max_bytes_s, false, Some(f)) {
            Ok(v) => v,
            Err(e) if e.starts_with("blocked_") || e == "invalid_scheme" || e == "invalid_url" => {
                write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_asset_host\"}"); return;
            }
            Err(_) => {
                write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"asset_fetch_failed\"}"); return;
            }
        };
        let (eff_url, _emb, content_type, body_bytes) = parse_curl_http_output(&raw_bytes, &eff_url);
        if !extract_fetch_host(&eff_url).map(|eh| is_ssrf_ip_host(&eh, false).is_none() && !query_grid_fetch_policy(f, &eh).blocked).unwrap_or(false) {
            write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_asset_host\"}"); return;
        }
        if check_ads && matches!(f.call_grid("BR12_AD", "is-ad-url", &[GridVal::Str(eff_url)]), Ok(GridVal::Bool(true))) {
            write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_ad_asset\"}"); return;
        }
        if check_ct_list && !matches!(f.call_grid("TL12", "is-allowed-asset-ct", &[GridVal::Str(content_type.clone())]), Ok(GridVal::Bool(true))) {
            write_simple_json(writer, "415 Unsupported Media Type", "{\"ok\":false,\"error\":\"blocked_asset_type\"}"); return;
        }
        let ct_base = clean_hdr_val(content_type.split(';').next().unwrap_or(""), 80).to_ascii_lowercase();
        let cap = body_bytes.len().min(max_bytes);
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {ct_base}\r\nContent-Length: {cap}\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nCache-Control: {cache_ctrl}\r\nConnection: close\r\n\r\n");
        let _ = writer.write_all(head.as_bytes()); let _ = writer.write_all(&body_bytes[..cap]); let _ = writer.flush();
        return;
    }
    let mut stream_url = u.to_string();
    let mut stream_ip: Option<(String, u16, std::net::IpAddr)> = None;
    for _hop in 0..=5 {
        let Some((h, p)) = extract_fetch_host_port(&stream_url) else {
            write_simple_json(writer, "403 Forbidden", err_host); return;
        };
        let Ok(ip) = resolve_safe_ip(&h, p, false) else {
            write_simple_json(writer, "403 Forbidden", err_host); return;
        };
        if fab.as_deref_mut().map(|f| query_grid_fetch_policy(f, &h).blocked).unwrap_or(false) {
            write_simple_json(writer, "403 Forbidden", err_host); return;
        }
        let mut head_cmd = std::process::Command::new("curl");
        if ipv4 { head_cmd.arg("-4"); }
        let bare = h.trim_matches(|c| c == '[' || c == ']').to_string();
        if bare.parse::<std::net::IpAddr>().is_err() {
            head_cmd.args(["--resolve", &format!("{bare}:{p}:{ip}")]);
        }
        let h_out = head_cmd.args(["-sS", "-I", "--max-time", "5", "--proto", proto, "-A", ua, "--", &stream_url]).output();
        if let Ok(o) = h_out {
            if o.status.success() {
                let (code, loc_opt) = parse_first_status_and_location(&o.stdout);
                if matches!(code, 301 | 302 | 303 | 307 | 308) {
                    if let Some(next) = loc_opt.and_then(|l| resolve_redirect_url(&stream_url, &l)) {
                        stream_url = next;
                        continue;
                    }
                    write_simple_json(writer, "403 Forbidden", err_host); return;
                }
            }
        }
        stream_ip = Some((bare, p, ip));
        break;
    }
    let Some((s_bare, s_port, s_ip)) = stream_ip else {
        write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"too_many_redirects\"}"); return;
    };
    let mut cmd = std::process::Command::new("curl");
    if ipv4 { cmd.arg("-4"); }
    if s_bare.parse::<std::net::IpAddr>().is_err() {
        cmd.args(["--resolve", &format!("{s_bare}:{s_port}:{s_ip}")]);
    }
    cmd.args(["-fsS", "-i", "--max-time", &max_time, "--max-filesize", &max_bytes_s, "--proto", proto, "-A", ua]);
    if let Some(rg) = clean_range_val(&get_s("range")) { cmd.args(["-H", &format!("Range: {rg}")]); }
    let mut child = match cmd.args(["--", &stream_url]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn() {
        Ok(c) => c,
        Err(_) => { write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"spawn_failed\"}"); return; }
    };
    let Some(mut out) = child.stdout.take() else { let _ = child.kill(); let _ = child.wait(); write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"pipe_failed\"}"); return; };
    let default_ct = clean_hdr_val(&get_s("default_ct"), 64);
    let (mut hdr_buf, mut tmp) = (Vec::with_capacity(4096), [0u8; 4096]);
    let (status_line, content_type, content_range, content_length, body_start) = loop {
        let (mut off, mut done) = (0usize, None);
        while off < hdr_buf.len() && hdr_buf[off..].starts_with(b"HTTP/") {
            let sep = match (find_subseq(&hdr_buf[off..], b"\r\n\r\n").map(|p| (p, 4usize)), find_subseq(&hdr_buf[off..], b"\n\n").map(|p| (p, 2usize))) {
                (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
                (a, b) => a.or(b),
            };
            let Some((pos, slen)) = sep else { break; };
            let block = String::from_utf8_lossy(&hdr_buf[off..off + pos]).to_string();
            off += pos + slen;
            let mut lines = block.lines();
            let code = lines.next().unwrap_or("HTTP/1.1 200 OK").split_whitespace().nth(1).unwrap_or("200");
            if matches!(code, "100" | "301" | "302" | "303" | "307" | "308") { continue; }
            let st = if code == "206" { "206 Partial Content" } else { "200 OK" };
            let (mut ct, mut cr, mut cl) = (if default_ct.is_empty() { "application/octet-stream".into() } else { default_ct.clone() }, None, None);
            for line in lines {
                if let Some((k, v)) = line.split_once(':') {
                    let vt = clean_hdr_val(v.trim(), 160);
                    match k.trim().to_ascii_lowercase().as_str() {
                        "content-type" if !vt.is_empty() => ct = vt,
                        "content-range" if !vt.is_empty() => cr = Some(vt),
                        "content-length" if !vt.is_empty() && vt.chars().all(|c| c.is_ascii_digit()) => cl = Some(vt),
                        _ => {}
                    }
                }
            }
            done = Some((st.to_string(), ct, cr, cl, off)); break;
        }
        if let Some(res) = done { break res; }
        if hdr_buf.len() >= 32_768 { let _ = child.kill(); let _ = child.wait(); write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"bad_upstream_headers\"}"); return; }
        match out.read(&mut tmp) {
            Ok(0) => { let _ = child.wait(); write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"empty_stream\"}"); return; }
            Ok(n) => hdr_buf.extend_from_slice(&tmp[..n]),
            Err(_) => { let _ = child.kill(); let _ = child.wait(); write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"read_failed\"}"); return; }
        }
    };
    let ct_clean = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if block_html && ct_clean.contains("text/html") { let _ = child.kill(); let _ = child.wait(); write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"blocked_html_media\"}"); return; }
    let ct_out = if ct_clean.is_empty() { "application/octet-stream" } else { ct_clean.as_str() };
    let mut head = format!("HTTP/1.1 {status_line}\r\nContent-Type: {ct_out}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nCache-Control: {cache_ctrl}\r\n");
    if let Some(cr) = content_range { head.push_str(&format!("Content-Range: {cr}\r\n")); }
    if let Some(cl) = content_length { head.push_str(&format!("Content-Length: {cl}\r\n")); }
    let disp = clean_hdr_val(&get_s("disposition"), 128);
    if !disp.is_empty() { head.push_str(&format!("Content-Disposition: {disp}\r\n")); }
    head.push_str("Connection: close\r\n\r\n");
    if writer.write_all(head.as_bytes()).is_err() { let _ = child.kill(); let _ = child.wait(); return; }
    let rem = &hdr_buf[body_start..];
    let first = rem.len().min(max_bytes);
    if first > 0 && writer.write_all(&rem[..first]).is_err() { let _ = child.kill(); let _ = child.wait(); return; }
    let (mut total, mut buf) = (first, [0u8; 16384]);
    while total < max_bytes {
        match out.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => { let t = n.min(max_bytes - total); if writer.write_all(&buf[..t]).is_err() { let _ = child.kill(); break; } total += t; }
        }
    }
    let _ = writer.flush(); let _ = child.wait();
}
pub fn host_http_fetch_opts(raw_url: &str, post_body: Option<&str>, allow_local: bool, mut fab: Option<&mut GridFabric>) -> GridVal {
    if crate::sandbox::is_sandboxed() {
        return host_http_fetch_err(raw_url, "sandbox", "blocked_by_sandbox");
    }
    let url = raw_url.trim();
    if url.is_empty() || url.len() > 2048 || url.starts_with('-') || url.contains(['\r', '\n', '\0']) {
        return host_http_fetch_err(url, "guard", "invalid_url");
    }
    let Some(host) = extract_fetch_host(url) else {
        return host_http_fetch_err(url, "guard", "invalid_scheme");
    };
    if let Some(reason) = is_ssrf_ip_host(&host, allow_local) {
        return host_http_fetch_err(url, "guard", reason);
    }
    let pol = fab.as_deref_mut().map(|f| query_grid_fetch_policy(f, &host)).unwrap_or_default();
    if pol.blocked {
        return host_http_fetch_err(url, "guard", "blocked_private_domain");
    }
    let native_f_ptr = NATIVE_FETCH_CB.load(Ordering::SeqCst);
    if !native_f_ptr.is_null() {
        let cb: NativeFetchCb = unsafe { std::mem::transmute(native_f_ptr) };
        let post_bytes = post_body.unwrap_or("").as_bytes();
        let mut raw = Vec::<u8>::new();
        let rc = cb(
            url.as_ptr(), url.len(),
            post_bytes.as_ptr(), post_bytes.len(),
            pol.ua.as_ptr(), pol.ua.len(),
            vec_sink,
            (&mut raw as *mut Vec<u8>) as *mut c_void,
        );
        if rc != 0 || raw.is_empty() {
            return host_http_fetch_err(url, "native_mobile", &format!("native_fetch_rc_{rc}"));
        }
        let sep = match (find_subseq(&raw, b"\n\n").map(|p| (p, 2usize)), find_subseq(&raw, b"\r\n\r\n").map(|p| (p, 4usize))) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (a, b) => a.or(b),
        };
        let (effective_url, content_type, embeddable, body_bytes) = if let Some((pos, slen)) = sep {
            let hdr_txt = String::from_utf8_lossy(&raw[..pos]);
            let mut lines = hdr_txt.lines();
            let eff = lines.next().unwrap_or(url).trim().to_string();
            let ct = lines.next().unwrap_or("text/html").trim().to_string();
            let emb = lines.next().unwrap_or("0").trim() == "1";
            (if eff.is_empty() { url.to_string() } else { eff }, ct, emb, &raw[pos + slen..])
        } else {
            (url.to_string(), "text/html".into(), false, raw.as_slice())
        };
        let Some(eh) = extract_fetch_host(&effective_url) else {
            return host_http_fetch_err(&effective_url, "guard", "invalid_scheme");
        };
        if let Some(reason) = is_ssrf_ip_host(&eh, allow_local) {
            return host_http_fetch_err(&effective_url, "guard", reason);
        }
        if fab.as_deref_mut().map(|f| query_grid_fetch_policy(f, &eh).blocked).unwrap_or(false) {
            return host_http_fetch_err(&effective_url, "guard", "blocked_private_domain");
        }
        let cap = body_bytes.len().min(1_200_000);
        let body = String::from_utf8_lossy(&body_bytes[..cap]).to_string();
        let mut m = BTreeMap::new();
        m.insert("ok".into(), GridVal::Bool(true));
        m.insert("url".into(), GridVal::Str(url.to_string()));
        m.insert("effective_url".into(), GridVal::Str(effective_url));
        m.insert("embeddable".into(), GridVal::Bool(embeddable));
        m.insert("content_type".into(), GridVal::Str(content_type));
        m.insert("driver".into(), GridVal::Str("native_mobile".into()));
        m.insert("bytes".into(), GridVal::Int(body.len() as i64));
        m.insert("body".into(), GridVal::Str(body));
        return GridVal::map(m);
    }
    let plugin = std::env::var("K12_FETCH_PLUGIN").ok().filter(|s| !s.trim().is_empty());
    let (driver, checked_res) = if let Some(cmd) = plugin {
        let mut c = std::process::Command::new(&cmd);
        let wait_ms = std::env::var("K12_FETCH_WAIT_MS").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "3500".into());
        c.arg(url)
            .env("K12_FETCH_URL", url)
            .env("K12_FETCH_MAX_BYTES", "1200000")
            .env("K12_FETCH_WAIT_MS", wait_ms);
        if let Some(b) = post_body {
            c.env("K12_FETCH_METHOD", "POST").env("K12_FETCH_BODY", b);
        }
        let r = match c.output() {
            Err(e) => Err(format!("spawn_err:{e}")),
            Ok(o) if !o.status.success() => {
                let err_txt = String::from_utf8_lossy(&o.stderr).trim().to_string();
                Err(if err_txt.is_empty() { format!("exit_{}", o.status.code().unwrap_or(-1)) } else { err_txt.chars().take(180).collect() })
            }
            Ok(o) => Ok((url.to_string(), o.stdout)),
        };
        ("plugin", r)
    } else {
        let hdrs: &[&str] = if post_body.is_some() {
            &[]
        } else {
            &["Accept: text/html,application/xhtml+xml,application/json,*/*;q=0.8", "Sec-Fetch-Mode: navigate"]
        };
        let r = curl_fetch_checked(
            url, post_body, &pol.ua, hdrs, "=http,https",
            pol.ipv4, "10", "2097152", allow_local, fab.as_deref_mut(),
        );
        ("curl", r)
    };
    match checked_res {
        Err(msg) => {
            let drv = if msg.starts_with("blocked_") || msg == "invalid_scheme" || msg == "invalid_url" { "guard" } else { driver };
            host_http_fetch_err(url, drv, &msg)
        }
        Ok((eff_url_in, stdout)) => {
            let (effective_url, embeddable, content_type, body_bytes) = if driver == "curl"
                || stdout.starts_with(b"HTTP/")
                || find_subseq(&stdout, b"\n__K12_EFF_URL__").is_some()
            {
                let parsed = parse_curl_http_output(&stdout, &eff_url_in);
                let Some(eh) = extract_fetch_host(&parsed.0) else {
                    return host_http_fetch_err(&parsed.0, "guard", "invalid_scheme");
                };
                if let Some(reason) = is_ssrf_ip_host(&eh, allow_local) {
                    return host_http_fetch_err(&parsed.0, "guard", reason);
                }
                if fab.as_deref_mut().map(|f| query_grid_fetch_policy(f, &eh).blocked).unwrap_or(false) {
                    return host_http_fetch_err(&parsed.0, "guard", "blocked_private_domain");
                }
                parsed
            } else {
                (url.to_string(), false, "text/html".into(), stdout)
            };
            let cap = body_bytes.len().min(1_200_000);
            let body = String::from_utf8_lossy(&body_bytes[..cap]).to_string();
            let mut m = BTreeMap::new();
            m.insert("ok".into(), GridVal::Bool(true));
            m.insert("url".into(), GridVal::Str(url.to_string()));
            m.insert("effective_url".into(), GridVal::Str(effective_url));
            m.insert("embeddable".into(), GridVal::Bool(embeddable));
            m.insert("content_type".into(), GridVal::Str(content_type));
            m.insert("driver".into(), GridVal::Str(driver.to_string()));
            m.insert("bytes".into(), GridVal::Int(body.len() as i64));
            m.insert("body".into(), GridVal::Str(body));
            GridVal::map(m)
        }
    }
}
pub fn host_http_fetch(raw_url: &str, post_body: Option<&str>, fab: Option<&mut GridFabric>) -> GridVal {
    let allow_local = std::env::var("K12_FETCH_ALLOW_LOCAL")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    host_http_fetch_opts(raw_url, post_body, allow_local, fab)
}
pub fn host_http_fetch_many(urls: &[String], timeout_secs: u64, fab: &mut GridFabric) -> GridVal {
    let allow_local = std::env::var("K12_FETCH_ALLOW_LOCAL")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let max_t = timeout_secs.clamp(2, 10).to_string();
    let cap_n = urls.len().min(8);
    let mut results: Vec<Option<GridVal>> = vec![None; cap_n];
    let mut jobs: Vec<(usize, String, bool, String)> = Vec::new();
    for (idx, raw) in urls.iter().take(cap_n).enumerate() {
        let u = raw.trim().to_string();
        if u.is_empty() || u.len() > 2048 || u.starts_with('-') || u.contains(['\r', '\n', '\0']) {
            results[idx] = Some(host_http_fetch_err(&u, "guard", "invalid_url"));
            continue;
        }
        let Some(host) = extract_fetch_host(&u) else {
            results[idx] = Some(host_http_fetch_err(&u, "guard", "invalid_scheme"));
            continue;
        };
        if let Some(reason) = is_ssrf_ip_host(&host, allow_local) {
            results[idx] = Some(host_http_fetch_err(&u, "guard", reason));
            continue;
        }
        let pol = query_grid_fetch_policy(fab, &host);
        if pol.blocked {
            results[idx] = Some(host_http_fetch_err(&u, "guard", "blocked_private_domain"));
            continue;
        }
        jobs.push((idx, u, pol.ipv4, pol.ua));
    }
    let fetched: Vec<(usize, String, Result<std::process::Output, String>)> = std::thread::scope(|s| {
        let handles: Vec<_> = jobs.into_iter().map(|(idx, u, ipv4, ua)| {
            let mt = max_t.as_str();
            s.spawn(move || {
                let mut c = std::process::Command::new("curl");
                if ipv4 { c.arg("-4"); }
                c.args([
                    "-fsSL", "-i", "-w", "\n__K12_EFF_URL__%{url_effective}",
                    "--max-time", mt, "--max-filesize", "524288",
                    "--proto", "=http,https", "--proto-redir", "=http,https",
                    "-A", &ua,
                    "-H", "Accept: application/json,text/html,application/xml,*/*;q=0.8",
                    "--", &u,
                ]);
                let res = c.output().map_err(|e| format!("spawn_err:{e}"));
                (idx, u, res)
            })
        }).collect();
        handles.into_iter().map(|h| h.join().unwrap_or_else(|_| (usize::MAX, String::new(), Err("thread_panic".into())))).collect()
    });
    for (idx, u, res) in fetched {
        if idx >= cap_n { continue; }
        let val = match res {
            Err(e) => host_http_fetch_err(&u, "curl", &e),
            Ok(out) if !out.status.success() => {
                let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let snippet = if err_txt.is_empty() {
                    format!("exit_{}", out.status.code().unwrap_or(-1))
                } else {
                    err_txt.chars().take(160).collect()
                };
                host_http_fetch_err(&u, "curl", &snippet)
            }
            Ok(out) => {
                let (effective_url, embeddable, content_type, body_bytes) = parse_curl_http_output(&out.stdout, &u);
                let Some(eh) = extract_fetch_host(&effective_url) else {
                    results[idx] = Some(host_http_fetch_err(&effective_url, "guard", "invalid_scheme"));
                    continue;
                };
                if let Some(reason) = is_ssrf_ip_host(&eh, allow_local) {
                    results[idx] = Some(host_http_fetch_err(&effective_url, "guard", reason));
                    continue;
                }
                if query_grid_fetch_policy(fab, &eh).blocked {
                    results[idx] = Some(host_http_fetch_err(&effective_url, "guard", "blocked_private_domain"));
                    continue;
                }
                let cap = body_bytes.len().min(262_144);
                let body = String::from_utf8_lossy(&body_bytes[..cap]).to_string();
                let mut m = BTreeMap::new();
                m.insert("ok".into(), GridVal::Bool(true));
                m.insert("url".into(), GridVal::Str(u));
                m.insert("effective_url".into(), GridVal::Str(effective_url));
                m.insert("embeddable".into(), GridVal::Bool(embeddable));
                m.insert("content_type".into(), GridVal::Str(content_type));
                m.insert("driver".into(), GridVal::Str("curl_many".into()));
                m.insert("bytes".into(), GridVal::Int(body.len() as i64));
                m.insert("body".into(), GridVal::Str(body));
                GridVal::map(m)
            }
        };
        results[idx] = Some(val);
    }
    GridVal::list(results.into_iter().map(|o| o.unwrap_or_else(|| host_http_fetch_err("", "guard", "missing"))).collect())
}
fn handle_stream_proxy_locked<W: Write>(sp: &BTreeMap<String, GridVal>, writer: &mut W, fab_lock: &Arc<Mutex<GridFabric>>) {
    let get_s = |k: &str| sp.get(k).map(|v| v.as_str_owned()).unwrap_or_default();
    let get_b = |k: &str| sp.get(k).map(|v| v.as_bool()).unwrap_or(false);
    let (check_ads, check_ct_list) = (get_b("check_ads"), get_b("check_ct_list"));
    if !check_ads && !check_ct_list {
        handle_stream_proxy(sp, writer, None);
        return;
    }
    let url = get_s("url");
    let u = url.trim();
    let valid = !u.is_empty() && u.len() <= 4096 && !u.starts_with('-') && !u.contains(['\r', '\n', '\0']);
    let Some(host) = (if valid { extract_fetch_host(u) } else { None }) else {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_asset_host\"}");
        return;
    };
    if is_ssrf_ip_host(&host, false).is_some() {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_asset_host\"}");
        return;
    }
    let proto = if get_s("proto") == "=https" { "=https" } else { "=http,https" };
    let (ipv4, ua_c) = (get_b("ipv4"), clean_hdr_val(&get_s("ua"), 96));
    let ua = if ua_c.is_empty() { "K12-Pure/1.0" } else { ua_c.as_str() };
    let max_time = sp.get("max_time").map(|v| v.as_i64()).unwrap_or(10).clamp(1, 60).to_string();
    let max_bytes = sp.get("max_bytes").map(|v| v.as_i64()).unwrap_or(2_097_152).clamp(1, 62_914_560) as usize;
    let max_bytes_s = max_bytes.to_string();
    let cc_c = clean_hdr_val(&get_s("cache_control"), 64);
    let cache_ctrl = if cc_c.is_empty() { "no-store" } else { cc_c.as_str() };
    let mut cmd = std::process::Command::new("curl");
    if ipv4 { cmd.arg("-4"); }
    let out = match cmd.args(["-fsSL", "-i", "-w", "\n__K12_EFF_URL__%{url_effective}", "--max-time", &max_time, "--max-filesize", &max_bytes_s, "--proto", proto, "--proto-redir", proto, "-A", ua, "--", u]).output() {
        Ok(o) if o.status.success() => o,
        _ => { write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"asset_fetch_failed\"}"); return; }
    };
    let (eff_url, _emb, content_type, body_bytes) = parse_curl_http_output(&out.stdout, u);
    let Some(eh) = extract_fetch_host(&eff_url) else {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_asset_host\"}"); return;
    };
    if is_ssrf_ip_host(&eh, false).is_some() {
        write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_asset_host\"}"); return;
    }
    if let Ok(mut f) = fab_lock.lock() {
        if query_grid_fetch_policy(&mut f, &eh).blocked {
            write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_asset_host\"}"); return;
        }
        if check_ads && matches!(f.call_grid("BR12_AD", "is-ad-url", &[GridVal::Str(eff_url)]), Ok(GridVal::Bool(true))) {
            write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"blocked_ad_asset\"}"); return;
        }
        if check_ct_list && !matches!(f.call_grid("TL12", "is-allowed-asset-ct", &[GridVal::Str(content_type.clone())]), Ok(GridVal::Bool(true))) {
            write_simple_json(writer, "415 Unsupported Media Type", "{\"ok\":false,\"error\":\"blocked_asset_type\"}"); return;
        }
    }
    let ct_base = clean_hdr_val(content_type.split(';').next().unwrap_or(""), 80).to_ascii_lowercase();
    let cap = body_bytes.len().min(max_bytes);
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {ct_base}\r\nContent-Length: {cap}\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nCache-Control: {cache_ctrl}\r\nConnection: close\r\n\r\n");
    let _ = writer.write_all(head.as_bytes());
    let _ = writer.write_all(&body_bytes[..cap]);
    let _ = writer.flush();
}
struct ActiveGuard(Arc<AtomicUsize>);
impl Drop for ActiveGuard {
    fn drop(&mut self) { self.0.fetch_sub(1, Ordering::AcqRel); }
}
fn handle_http_conn_shared(mut stream: TcpStream, fab_lock: Arc<Mutex<GridFabric>>, transport: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let mut reader = BufReader::new(match stream.try_clone() { Ok(c) => c, Err(_) => return });
    let Some(req) = parse_http_request(&mut reader, transport) else { return; };
    drop(reader);
    let prepared = {
        let Ok(mut fab) = fab_lock.lock() else { return; };
        if let Err(e) = fab.refresh_if_stale() { eprintln!("RELOAD_ERR: {e}"); }
        eval_http_request(req, &mut fab)
    };
    match prepared {
        PreparedHttpResp::PackPublic { bytes, ct, cc } => {
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nCache-Control: {cc}\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", bytes.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&bytes);
            let _ = stream.flush();
        }
        PreparedHttpResp::LocalFile { full_path, ct, cc, range, head_only } => write_local_file(&mut stream, &full_path, &ct, &cc, range.as_deref(), head_only),
        PreparedHttpResp::StreamProxy(sp) => handle_stream_proxy_locked(&sp, &mut stream, &fab_lock),
        PreparedHttpResp::VoiceClone(vc) => handle_voice_clone(&vc, &mut stream, Some(&fab_lock)),
        PreparedHttpResp::VoiceProfile(vp) => handle_voice_profile(&vp, &mut stream),
        PreparedHttpResp::Research(rm) => handle_research(&rm, &mut stream, Some(&fab_lock)),
        PreparedHttpResp::LlmGen(lm) => handle_llm_gen(&lm, &mut stream, Some(&fab_lock)),
        PreparedHttpResp::PageProxy(pg) => handle_page_proxy(&pg, &mut stream, Some(&fab_lock)),
        PreparedHttpResp::StudioRender(sr) => handle_studio_render(sr, &mut stream),
        PreparedHttpResp::PreviewPng(svg) => handle_preview_png(svg, &mut stream),
        PreparedHttpResp::Standard { status, headers, body } => write_prepared_standard(&mut stream, status, &headers, &body),
    }
}
fn dispatch_conn(mut conn: TcpStream, fab_lock: &Arc<Mutex<GridFabric>>, active: &Arc<AtomicUsize>, transport: &'static str) {
    const MAX_WORKERS: usize = 32;
    let cur = active.fetch_add(1, Ordering::AcqRel);
    if cur >= MAX_WORKERS {
        active.fetch_sub(1, Ordering::AcqRel);
        let _ = conn.write_all(b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = conn.flush();
        return;
    }
    let f = Arc::clone(fab_lock);
    let a = Arc::clone(active);
    std::thread::spawn(move || {
        let _g = ActiveGuard(a);
        handle_http_conn_shared(conn, f, transport);
    });
}
pub fn serve_loop(listener: TcpListener, fab: GridFabric, transport: &str) {
    let tr: &'static str = match transport {
        "tls_plugin" => "tls_plugin",
        "plain_local" => "plain_local",
        "https" => "https",
        _ => "plain_local",
    };
    let fab_lock = Arc::new(Mutex::new(fab));
    let active = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming().flatten() {
        dispatch_conn(conn, &fab_lock, &active, tr);
    }
}
pub fn serve_with_tls_plugin(plugin_cmd: &str, port: u16, cert: &str, key: &str, cold_path: &Path) {
    let fab = match GridFabric::open_cold(cold_path) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
    let listener = match TcpListener::bind(("127.0.0.1", 0)) { Ok(l) => l, Err(e) => { eprintln!("BIND_ERR: {e}"); std::process::exit(1); } };
    let upstream_port = match listener.local_addr() { Ok(a) => a.port(), Err(e) => { eprintln!("ADDR_ERR: {e}"); std::process::exit(1); } };
    let mut child = match std::process::Command::new(plugin_cmd)
        .env("K12_TLS_LISTEN", format!("127.0.0.1:{port}"))
        .env("K12_TLS_UPSTREAM", format!("127.0.0.1:{upstream_port}"))
        .env("K12_TLS_CERT", cert)
        .env("K12_TLS_KEY", key)
        .env("K12_TLS_ALPN", "khttp/12,http/1.1")
        .spawn() {
            Ok(c) => c,
            Err(e) => { eprintln!("TLS_PLUGIN_ERR: {plugin_cmd}: {e}"); std::process::exit(1); }
        };
    let fab_lock = Arc::new(Mutex::new(fab));
    let active = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming().flatten() {
        dispatch_conn(conn, &fab_lock, &active, "tls_plugin");
    }
    let _ = child.kill();
    let _ = child.wait();
}
