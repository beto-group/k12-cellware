//! K12 Pure-Rust Zero-Python Zero-Whisper Voice & Media Microkernel (`std`-only, zero crates).
//! - Core DSP (Radix-2 FFT512, NeMo-80 Mel, 32-iter Fast Griffin-Lim), silence chunking, WAV/media I/O.
//! - Zero-`ffprobe` container inspector (`probe_media_container`: WAV, MP4/MOV/M4A, MKV/WebM, MP3).
//! - Unified `K12GraphRunner` (`run_graph`) with 8-lane cache-tiled matmul (`matmul_tiled8_add`) & NEON dot.
//! - Legacy ONNX Runtime / Parakeet / Kokoro lives in `src/voice_ort.rs` (`#[cfg(not(k12_zero_ort))]`).
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;
use crate::vm::{GridFabric, GridVal};

#[cfg(not(k12_zero_ort))]
#[path = "voice_ort.rs"]
mod voice_ort;
#[cfg(not(k12_zero_ort))]
pub use voice_ort::*;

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

pub struct TranscriptSegment {
    pub start_s: f64,
    pub end_s: f64,
    pub text: String,
}
impl TranscriptSegment {
    pub fn to_grid_val(&self) -> GridVal {
        let mut m = BTreeMap::new();
        m.insert("start_s".into(), GridVal::Float((self.start_s * 100.0).round() / 100.0));
        m.insert("end_s".into(), GridVal::Float((self.end_s * 100.0).round() / 100.0));
        m.insert("text".into(), GridVal::Str(self.text.clone()));
        GridVal::map(m)
    }
}
pub struct SttResult {
    pub text: String,
    pub raw_text: String,
    pub segments: Vec<TranscriptSegment>,
    pub audio_sec: f64,
    pub elapsed_ms: i64,
    pub rtf_x: f64,
    pub chunks: usize,
}
/// Computes (start_sample, end_sample, drop_head_frames, drop_tail_frames) for 16kHz PCM.
#[allow(dead_code)]
pub fn build_chunk_windows(total_samples: usize) -> Vec<(usize, usize, usize, usize)> {
    const SR: usize = 16_000;
    const WIN: usize = 30 * SR;
    const STEP: usize = 28 * SR; // 2s overlap (1s trimmed on inner seams)
    const SINGLE_MAX: usize = 32 * SR;
    if total_samples == 0 {
        return Vec::new();
    }
    if total_samples <= SINGLE_MAX {
        return vec![(0, total_samples, 0, 0)];
    }
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < total_samples {
        let end = (pos + WIN).min(total_samples);
        let drop_head = if pos == 0 { 0 } else { 12 }; // ~0.96s @ 80ms/frame
        let drop_tail = if end == total_samples { 0 } else { 12 };
        out.push((pos, end, drop_head, drop_tail));
        if end == total_samples { break; }
        pos += STEP;
    }
    out
}
/// Silence-aware chunking: prefers quietest 50ms breath gap in [24s..30s] (zero overlap seam!).
pub fn build_silence_chunk_windows(pcm: &[f32]) -> Vec<(usize, usize, usize, usize)> {
    const SR: usize = 16_000;
    const WIN: usize = 30 * SR;
    const MIN_SEEK: usize = 24 * SR;
    const STEP: usize = 28 * SR;
    const SINGLE_MAX: usize = 32 * SR;
    const RMS_STEP: usize = 800; // 50ms
    const SILENCE_RMS: f32 = 0.025;
    if pcm.is_empty() {
        return Vec::new();
    }
    if pcm.len() <= SINGLE_MAX {
        return vec![(0, pcm.len(), 0, 0)];
    }
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut prev_overlapped = false;
    while pos < pcm.len() {
        if pcm.len() - pos <= SINGLE_MAX {
            out.push((pos, pcm.len(), if prev_overlapped { 12 } else { 0 }, 0));
            break;
        }
        let seek_lo = (pos + MIN_SEEK).min(pcm.len());
        let seek_hi = (pos + WIN).min(pcm.len());
        let mut best_rms = f32::INFINITY;
        let mut best_mid = seek_hi;
        let mut i = seek_lo;
        while i + RMS_STEP <= seek_hi {
            let mut sum_sq = 0.0f32;
            for &x in &pcm[i..i + RMS_STEP] { sum_sq += x * x; }
            let rms = (sum_sq / (RMS_STEP as f32)).sqrt();
            if rms < best_rms {
                best_rms = rms;
                best_mid = i + RMS_STEP / 2;
            }
            i += RMS_STEP;
        }
        let dh = if prev_overlapped { 12 } else { 0 };
        if best_rms < SILENCE_RMS && best_mid > pos + 16_000 {
            out.push((pos, best_mid, dh, 0));
            pos = best_mid;
            prev_overlapped = false;
        } else {
            let end = (pos + WIN).min(pcm.len());
            out.push((pos, end, dh, 12));
            if end == pcm.len() { break; }
            pos += STEP;
            prev_overlapped = true;
        }
    }
    out
}

pub struct SpeakerDna {
    pub f0_hz: f32,
    pub brightness: f32,
    pub rms: f32,
    #[cfg_attr(k12_zero_ort, allow(dead_code))]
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

#[derive(Clone, Debug)]
#[cfg_attr(k12_zero_ort, allow(dead_code))]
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
#[cfg_attr(k12_zero_ort, allow(dead_code))]
pub fn pause_samples_16k(pause_ms: u32) -> usize {
    ((16_000u64 * pause_ms.min(2000) as u64) / 1000) as usize
}
#[cfg_attr(k12_zero_ort, allow(dead_code))]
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
#[cfg_attr(k12_zero_ort, allow(dead_code))]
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
#[cfg(target_os = "macos")]
fn decode_with_afconvert(in_path: &Path) -> Option<Vec<f32>> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    let tmp_wav = std::env::temp_dir().join(format!("k12_afc_{}_{}.wav", std::process::id(), stamp));
    let ok = Command::new("/usr/bin/afconvert")
        .args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1"])
        .arg(in_path)
        .arg(&tmp_wav)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let res = if ok { decode_wav_pcm16k_file(&tmp_wav).ok() } else { None };
    let _ = fs::remove_file(&tmp_wav);
    res
}
pub fn wav_is_16k_mono(raw: &[u8]) -> bool {
    if raw.len() < 44 || &raw[0..4] != b"RIFF" || &raw[8..12] != b"WAVE" {
        return false;
    }
    let ch = u16::from_le_bytes([raw[22], raw[23]]);
    let sr = read_u32_le(raw, 24);
    ch == 1 && sr == 16_000
}
pub fn decode_audio_file_pcm16k(path: &Path) -> Result<Vec<f32>, String> {
    if let Ok(raw) = fs::read(path) {
        if wav_is_16k_mono(&raw) {
            if let Ok(pcm) = decode_wav_pcm16k_file(path) {
                return Ok(pcm);
            }
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(pcm) = decode_with_afconvert(path) {
        return Ok(pcm);
    }
    let ff = find_ffmpeg();
    if let Ok(mut child) = Command::new(ff)
        .args(["-nostdin", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        let mut buf = Vec::new();
        if let Some(mut out) = child.stdout.take() {
            let _ = out.read_to_end(&mut buf);
        }
        if child.wait().map(|s| s.success()).unwrap_or(false) {
            if let Some(pcm) = bytes_to_pcm16k(&buf) {
                return Ok(pcm);
            }
        }
    }
    Err("audio_decode_failed".into())
}
fn decode_media_pcm16k(url: &str) -> Option<(Vec<f32>, &'static str)> {
    let u = url.trim();
    if u.is_empty() || !crate::host::is_safe_public_url(u) {
        return None;
    }
    // Primary: direct ffmpeg with reconnect & 600s (10 min) cap
    let ff = find_ffmpeg();
    let mut ff_cmd = Command::new(ff);
    ff_cmd.args([
        "-nostdin", "-loglevel", "error",
        "-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_delay_max", "2",
        "-rw_timeout", "15000000",
        "-user_agent", "Mozilla/5.0",
    ]);
    if let Ok(mut child) = ff_cmd
        .args(["-protocol_whitelist", "http,https,tcp,tls,crypto", "-i", u, "-t", "600", "-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut out) = child.stdout.take() {
            let mut buf = Vec::with_capacity(1_200_000);
            let _ = out.by_ref().take(19_200_000).read_to_end(&mut buf);
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                if let Some(pcm) = bytes_to_pcm16k(&buf) {
                    return Some((pcm, "direct_ffmpeg"));
                }
            }
        }
    }
    // Fallback 1: curl -4 piped into ffmpeg (bypasses IPv6 CDN DNS/TLS quirks)
    if let Ok(mut curl_child) = Command::new("curl")
        .args([
            "-4", "-fsSL", "--max-time", "45", "--max-filesize", "104857600",
            "--proto", "=http,https", "--proto-redir", "=http,https",
            "-A", "Mozilla/5.0", "--", u,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(curl_out) = curl_child.stdout.take() {
            if let Ok(mut ff_child) = Command::new(ff)
                .args(["-nostdin", "-loglevel", "error", "-i", "pipe:0", "-t", "600", "-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1"])
                .stdin(Stdio::from(curl_out))
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                let mut buf = Vec::with_capacity(1_200_000);
                if let Some(mut out) = ff_child.stdout.take() {
                    let _ = out.by_ref().take(19_200_000).read_to_end(&mut buf);
                }
                let ff_ok = ff_child.wait().map(|s| s.success()).unwrap_or(false);
                let _ = curl_child.kill();
                let _ = curl_child.wait();
                if ff_ok {
                    if let Some(p) = bytes_to_pcm16k(&buf) {
                        return Some((p, "curl4_ffmpeg"));
                    }
                }
            } else {
                let _ = curl_child.kill();
                let _ = curl_child.wait();
            }
        }
    }
    // Fallback 2 (macOS zero-ffmpeg): curl -4 to temp mp4 -> /usr/bin/afconvert
    #[cfg(target_os = "macos")]
    {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        let tmp_in = std::env::temp_dir().join(format!("k12_dl_{}_{}.mp4", std::process::id(), stamp));
        let ok = Command::new("curl")
            .args([
                "-4", "-fsSL", "--max-time", "45", "--max-filesize", "104857600",
                "--proto", "=http,https", "--proto-redir", "=http,https",
                "-A", "Mozilla/5.0", "-o",
            ])
            .arg(&tmp_in)
            .args(["--", u])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let res = if ok { decode_with_afconvert(&tmp_in).map(|p| (p, "curl4_afconvert")) } else { None };
        let _ = fs::remove_file(&tmp_in);
        if res.is_some() { return res; }
    }
    None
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
fn is_direct_media_url(u: &str) -> bool {
    let base = u.split('?').next().unwrap_or(u).split('#').next().unwrap_or(u).to_ascii_lowercase();
    [".mp4", ".mp3", ".wav", ".m4a", ".webm", ".ogg", ".flac", ".aac", ".mov", ".mkv"]
        .iter()
        .any(|ext| base.ends_with(ext))
}


#[cfg(k12_zero_ort)]
fn err_json(msg: &str) -> String {
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(false));
    m.insert("engine".into(), GridVal::Str("k12-pure-zero-ort".into()));
    m.insert("zero_ort".into(), GridVal::Bool(true));
    m.insert("zero_python".into(), GridVal::Bool(true));
    m.insert("zero_whisper".into(), GridVal::Bool(true));
    m.insert("error".into(), GridVal::Str(msg.to_string()));
    GridVal::map(m).to_json()
}
#[cfg(k12_zero_ort)]
pub fn clone_voice_with_fabric(_body_json: &str, _fab: &mut GridFabric) -> (bool, String) {
    (false, err_json("zero_ort_build_use_micro_stt"))
}
#[cfg(k12_zero_ort)]
pub fn run_voice_worker(_cold_path: &Path, _idle_secs: u64) {
    eprintln!("zero_ort_build: voice worker disabled");
}


// ============================================================================
// K12GraphRunner: Generic Grid-Declared Tensor Graph Interpreter (zero-ORT)
// Allows K12 grids (e.g. VC12_MICRO::asr-graph-spec, future Micro-TTS) to
// declare model architectures declaratively with 0 new lines of Rust.
// ============================================================================
#[derive(Clone, Debug)]
pub enum K12GraphOp {
    Conv1dSiluLn { c_in: usize, c_out: usize, k: usize, stride: usize, pad: usize, w: usize, b: usize, ln_w: usize, ln_b: usize },
    ResLnDwConvSwiGlu { d: usize, k: usize, dil: usize, ln_w: usize, ln_b: usize, dw_w: usize, dw_b: usize, w_up: usize, b_up: usize, w_dn: usize, b_dn: usize },
    LnLinearArgmax { d: usize, vocab: usize, ln_w: usize, ln_b: usize, w: usize, b: usize },
    LinearAct { in_d: usize, out_d: usize, act: u8, w: usize, b: usize },
}

pub fn parse_k12_graph_ops(gv: &GridVal) -> Result<Vec<K12GraphOp>, String> {
    let GridVal::List(items) = gv else { return Err("graph_spec_not_list".into()); };
    let mut ops = Vec::with_capacity(items.len());
    for item in items.iter() {
        let GridVal::Map(m) = item else { return Err("graph_op_not_map".into()); };
        let gi = |k: &str| -> Result<usize, String> {
            m.get(k).map(|v| v.as_i64().max(0) as usize).ok_or_else(|| format!("graph_missing:{k}"))
        };
        let kind = m.get("op").map(|v| v.as_str_owned()).unwrap_or_default();
        let op = match kind.as_str() {
            "conv1d_silu_ln" => K12GraphOp::Conv1dSiluLn {
                c_in: gi("c_in")?, c_out: gi("c_out")?, k: gi("k")?, stride: gi("stride")?, pad: gi("pad")?,
                w: gi("w")?, b: gi("b")?, ln_w: gi("ln_w")?, ln_b: gi("ln_b")?,
            },
            "res_ln_dwconv_swiglu" => K12GraphOp::ResLnDwConvSwiGlu {
                d: gi("d")?, k: gi("k")?, dil: gi("dil")?,
                ln_w: gi("ln_w")?, ln_b: gi("ln_b")?, dw_w: gi("dw_w")?, dw_b: gi("dw_b")?,
                w_up: gi("w_up")?, b_up: gi("b_up")?, w_dn: gi("w_dn")?, b_dn: gi("b_dn")?,
            },
            "ln_linear_argmax" => K12GraphOp::LnLinearArgmax {
                d: gi("d")?, vocab: gi("vocab")?, ln_w: gi("ln_w")?, ln_b: gi("ln_b")?, w: gi("w")?, b: gi("b")?,
            },
            "linear_act" => {
                let act_s = m.get("act").map(|v| v.as_str_owned()).unwrap_or_default();
                let act = match act_s.as_str() { "relu" => 1, "silu" => 2, _ => 0 };
                K12GraphOp::LinearAct { in_d: gi("in_d")?, out_d: gi("out_d")?, act, w: gi("w")?, b: gi("b")? }
            }
            _ => return Err(format!("graph_unknown_op:{kind}")),
        };
        ops.push(op);
    }
    if ops.is_empty() { return Err("graph_empty".into()); }
    Ok(ops)
}

#[inline]
pub fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    #[cfg(target_arch = "aarch64")]
    {
        unsafe {
            use std::arch::aarch64::{vaddvq_f32, vdupq_n_f32, vfmaq_f32, vld1q_f32};
            let mut acc0 = vdupq_n_f32(0.0);
            let mut acc1 = vdupq_n_f32(0.0);
            let mut i = 0usize;
            while i + 8 <= n {
                acc0 = vfmaq_f32(acc0, vld1q_f32(a.as_ptr().add(i)), vld1q_f32(b.as_ptr().add(i)));
                acc1 = vfmaq_f32(acc1, vld1q_f32(a.as_ptr().add(i + 4)), vld1q_f32(b.as_ptr().add(i + 4)));
                i += 8;
            }
            let mut s = vaddvq_f32(acc0) + vaddvq_f32(acc1);
            while i < n { s += a[i] * b[i]; i += 1; }
            return s;
        }
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let (mut a0, mut a1, mut a2, mut a3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut i = 0usize;
        while i + 4 <= n {
            a0 += a[i] * b[i];
            a1 += a[i + 1] * b[i + 1];
            a2 += a[i + 2] * b[i + 2];
            a3 += a[i + 3] * b[i + 3];
            i += 4;
        }
        let mut s = (a0 + a1) + (a2 + a3);
        while i < n { s += a[i] * b[i]; i += 1; }
        s
    }
}


#[inline]
fn log_add_exp(a: f32, b: f32) -> f32 {
    if a == f32::NEG_INFINITY { return b; }
    if b == f32::NEG_INFINITY { return a; }
    let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
    hi + (1.0 + (lo - hi).exp()).ln()
}

pub fn ctc_prefix_beam_decode(
    logits: &[f32],
    t_out: usize,
    vocab: usize,
    beam_w: usize,
    lex: &std::collections::HashSet<String>,
    lm_bonus: f32,
) -> String {
    if t_out == 0 || vocab == 0 || logits.len() < t_out * vocab {
        return String::new();
    }
    let bw = beam_w.max(1);
    let mut beams: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    beams.insert(String::new(), (0.0f32, f32::NEG_INFINITY));
    let mut lp = vec![0.0f32; vocab];
    for t in 0..t_out {
        let row = &logits[t * vocab..(t + 1) * vocab];
        let mut mx = f32::NEG_INFINITY;
        for &v in row { if v > mx { mx = v; } }
        let mut sum_e = 0.0f32;
        for i in 0..vocab { let e = (row[i] - mx).exp(); lp[i] = e; sum_e += e; }
        let lse = mx + sum_e.ln();
        for i in 0..vocab { lp[i] = row[i] - lse; }
        // Fast blank skip when blank probability > 0.995
        if lp[0] > -0.005 {
            for (_, v) in beams.iter_mut() {
                let tot = log_add_exp(v.0, v.1);
                v.0 = tot + lp[0];
                v.1 = f32::NEG_INFINITY;
            }
            continue;
        }
        let mut next: BTreeMap<String, (f32, f32)> = BTreeMap::new();
        for (pref, &(pb, pnb)) in &beams {
            let p_tot = log_add_exp(pb, pnb);
            let e0 = next.entry(pref.clone()).or_insert((f32::NEG_INFINITY, f32::NEG_INFINITY));
            e0.0 = log_add_exp(e0.0, p_tot + lp[0]);
            let last_ch = pref.chars().last();
            for c in 1..vocab.min(MICRO_VOCAB.len()) {
                let lpc = lp[c];
                if lpc < -6.0 { continue; } // prune tiny tail probabilities
                let ch = MICRO_VOCAB[c].chars().next().unwrap_or(' ');
                if last_ch == Some(ch) {
                    let es = next.entry(pref.clone()).or_insert((f32::NEG_INFINITY, f32::NEG_INFINITY));
                    es.1 = log_add_exp(es.1, pnb + lpc);
                    let mut np = pref.clone();
                    np.push(ch);
                    let en = next.entry(np).or_insert((f32::NEG_INFINITY, f32::NEG_INFINITY));
                    en.1 = log_add_exp(en.1, pb + lpc);
                } else {
                    let mut bonus = 0.0f32;
                    if ch == ' ' && lm_bonus > 0.0 && !lex.is_empty() {
                        if let Some(word) = pref.split_whitespace().last() {
                            if word.len() >= 2 && lex.contains(word) { bonus = lm_bonus; }
                        }
                    }
                    let mut np = pref.clone();
                    np.push(ch);
                    let en = next.entry(np).or_insert((f32::NEG_INFINITY, f32::NEG_INFINITY));
                    en.1 = log_add_exp(en.1, p_tot + lpc + bonus);
                }
            }
        }
        let mut ranked: Vec<(String, (f32, f32), f32)> = next
            .into_iter()
            .map(|(k, v)| { let sc = log_add_exp(v.0, v.1); (k, v, sc) })
            .collect();
        ranked.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        ranked.truncate(bw);
        beams = ranked.into_iter().map(|(k, v, _)| (k, v)).collect();
    }
    let mut best_s = String::new();
    let mut best_sc = f32::NEG_INFINITY;
    for (pref, (pb, pnb)) in beams {
        let mut sc = log_add_exp(pb, pnb);
        if lm_bonus > 0.0 && !lex.is_empty() && !pref.ends_with(' ') {
            if let Some(word) = pref.split_whitespace().last() {
                if word.len() >= 2 && lex.contains(word) { sc += lm_bonus; }
            }
        }
        if sc > best_sc { best_sc = sc; best_s = pref; }
    }
    best_s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn build_micro_lexicon(fab: &mut GridFabric, ctx_text: &str) -> std::collections::HashSet<String> {
    let mut lex = std::collections::HashSet::new();
    const COMMON: &[&str] = &[
        "the", "of", "and", "to", "in", "is", "you", "that", "it", "he", "was", "for", "on", "are",
        "as", "with", "his", "they", "at", "be", "this", "have", "from", "or", "one", "had", "by",
        "word", "but", "not", "what", "all", "were", "we", "when", "your", "can", "said", "there",
        "use", "an", "each", "which", "she", "do", "how", "their", "if", "will", "up", "other",
        "about", "out", "many", "then", "them", "these", "so", "some", "her", "would", "make",
        "like", "him", "into", "time", "has", "look", "two", "more", "write", "go", "see", "number",
        "no", "way", "could", "people", "my", "than", "first", "water", "been", "call", "who",
        "oil", "its", "now", "find", "long", "down", "day", "did", "get", "come", "made", "may",
        "part", "over", "new", "sound", "take", "only", "little", "work", "know", "place", "year",
        "live", "me", "back", "give", "most", "very", "after", "thing", "our", "just", "name",
        "good", "sentence", "man", "think", "say", "great", "where", "help", "through", "much",
        "before", "line", "right", "too", "mean", "old", "any", "same", "tell", "boy", "follow",
        "came", "want", "show", "also", "around", "form", "three", "small", "set", "put", "end",
        "does", "another", "well", "large", "must", "big", "even", "such", "because", "turn",
        "here", "why", "ask", "went", "men", "read", "need", "land", "different", "home", "us",
        "move", "try", "kind", "hand", "picture", "again", "change", "off", "play", "spell", "air",
        "away", "animal", "house", "point", "page", "letter", "mother", "answer", "found", "study",
        "still", "learn", "should", "world", "high", "every", "near", "add", "food", "between",
        "own", "below", "country", "plant", "last", "school", "father", "keep", "tree", "never",
        "start", "city", "earth", "eye", "light", "thought", "head", "under", "story", "saw",
        "left", "don't", "few", "while", "along", "might", "close", "something", "seem", "next",
        "hard", "open", "example", "begin", "life", "always", "those", "both", "paper", "together",
        "got", "group", "often", "run", "important", "until", "children", "side", "feet", "car",
        "mile", "night", "walk", "white", "sea", "began", "grow", "took", "river", "four", "carry",
        "state", "once", "book", "hear", "stop", "without", "second", "later", "miss", "idea",
        "enough", "eat", "face", "watch", "far", "real", "almost", "let", "above", "girl",
        "sometimes", "cut", "young", "talk", "soon", "list", "song", "being", "leave", "family",
        "five", "six", "seven", "eight", "nine", "ten", "served", "clock", "o'clock", "king",
        "queen", "room", "door", "voice", "eyes", "heart", "love", "wait", "build", "code", "rust",
        "model", "data", "audio", "speech", "music", "system", "local", "memory", "fuzzy", "search",
        "agent", "agents", "github", "youtube", "google", "openai", "claude", "python", "video",
        "browser", "server", "deploy", "token", "binary", "grid", "grids", "pure", "fast",
    ];
    for &w in COMMON { lex.insert(w.to_string()); }
    for tok in ctx_text.split(|c: char| !c.is_ascii_alphabetic() && c != '\'') {
        let lw = tok.to_ascii_lowercase();
        if lw.len() >= 2 && lw.len() <= 24 { lex.insert(lw); }
    }
    if let Ok(GridVal::List(xs)) = fab.call_grid("SPELL12", "vocab-list", &[]) {
        for x in xs.iter() {
            let s = x.as_str_owned().to_ascii_lowercase();
            if s.len() >= 2 { lex.insert(s); }
        }
    }
    lex
}

/// Zero-ORT Pure-Rust Griffin-Lim mel-log[80, frames] -> 16 kHz PCM synthesizer.
#[allow(dead_code)]
pub fn synth_mel80_griffin_lim(mel_log: &[f32], frames: usize, iters: usize) -> Vec<f32> {
    const N_FFT: usize = 512;
    const HOP: usize = 160;
    const N_FREQS: usize = 257;
    if frames == 0 || mel_log.len() < 80 * frames { return Vec::new(); }
    let fb = build_nemo80_mel_fb();
    let mut col_sum = [0.0f32; N_FREQS];
    for m in 0..80 {
        for k in 0..N_FREQS { col_sum[k] += fb[m * N_FREQS + k]; }
    }
    let mut mag = vec![0.0f32; frames * N_FREQS];
    for t in 0..frames {
        for k in 0..N_FREQS {
            let mut acc = 0.0f32;
            for m in 0..80 {
                let pwr = mel_log[m * frames + t].clamp(-12.0, 8.0).exp();
                acc += fb[m * N_FREQS + k] * pwr;
            }
            let denom = col_sum[k].max(1e-4);
            mag[t * N_FREQS + k] = (acc / denom).max(0.0).sqrt();
        }
    }
    let mut win = [0.0f32; N_FFT];
    for i in 0..400 {
        win[56 + i] = 0.5 * (1.0 - (2.0 * std::f32::consts::PI * (i as f32) / 399.0).cos());
    }
    let out_len = frames * HOP + N_FFT;
    let mut rng = 0x9E37_79B9u32;
    let mut phase = vec![0.0f32; frames * N_FREQS];
    for ph in &mut phase {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        let u = (rng as f32) / (u32::MAX as f32);
        *ph = (u * 2.0 - 1.0) * std::f32::consts::PI;
    }
    let mut prev_re = vec![0.0f32; frames * N_FREQS];
    let mut prev_im = vec![0.0f32; frames * N_FREQS];
    let mut y = vec![0.0f32; out_len];
    let mut wsum = vec![0.0f32; out_len];
    let mut re = [0.0f32; N_FFT];
    let mut im = [0.0f32; N_FFT];
    let n_it = iters.max(1).min(48);
    let alpha = 0.95f32;
    for it in 0..n_it {
        y.fill(0.0);
        wsum.fill(0.0);
        for t in 0..frames {
            for k in 0..N_FREQS {
                let idx = t * N_FREQS + k;
                let mg = mag[idx];
                let ph = phase[idx];
                let tr = mg * ph.cos();
                let ti = mg * ph.sin();
                let (er, ei) = if it == 0 {
                    (tr, ti)
                } else {
                    (tr + alpha * (tr - prev_re[idx]), ti + alpha * (ti - prev_im[idx]))
                };
                prev_re[idx] = tr;
                prev_im[idx] = ti;
                re[k] = er;
                im[k] = -ei; // conjugate for IFFT via forward fft512
            }
            for k in 1..N_FREQS - 1 {
                re[N_FFT - k] = re[k];
                im[N_FFT - k] = -im[k];
            }
            fft512(&mut re, &mut im);
            let off = t * HOP;
            for n in 0..N_FFT {
                let s = (re[n] / (N_FFT as f32)) * win[n];
                y[off + n] += s;
                wsum[off + n] += win[n] * win[n];
            }
        }
        for n in 0..out_len {
            if wsum[n] > 1e-2 { y[n] /= wsum[n]; } else { y[n] = 0.0; }
        }
        for t in 0..frames {
            let off = t * HOP;
            for n in 0..N_FFT { re[n] = y[off + n] * win[n]; im[n] = 0.0; }
            fft512(&mut re, &mut im);
            for k in 0..N_FREQS { phase[t * N_FREQS + k] = im[k].atan2(re[k]); }
        }
    }
    let start = (N_FFT / 2).min(y.len());
    let end = (start + frames * HOP).min(y.len());
    let mut out = y[start..end].to_vec();
    let pk = out.iter().fold(0.0f32, |m, &v| if v.is_finite() { m.max(v.abs()) } else { m });
    if pk > 1e-6 {
        for v in &mut out { *v = if v.is_finite() { (*v / pk) * 0.9 } else { 0.0 }; }
    }
    out
}



/// 8-lane cache-tiled linear layer (`y = act(x @ W^T + b)` or `y += x @ W^T + b`).
/// Inspired by `whisper.blood`: loads each weight row ONCE per 8-frame tile to reduce weight reads up to 8x.
#[inline]
fn matmul_tiled8_add(
    x: &[f32],
    w: &[f32],
    b: &[f32],
    y: &mut [f32],
    t_cur: usize,
    in_d: usize,
    out_d: usize,
    act: u8,
    add_res: bool,
) {
    #[cfg(target_os = "macos")]
    {
        let work = t_cur.saturating_mul(in_d).saturating_mul(out_d);
        if work >= 4_000_000 || std::env::var("K12_METAL").ok().as_deref() == Some("1") {
            if crate::metal::matmul_gpu(x, w, b, y, t_cur, in_d, out_d, act, add_res).is_ok() {
                return;
            }
        }
    }
    let mut tb = 0usize;
    while tb < t_cur {
        let lanes = (t_cur - tb).min(8);
        for o in 0..out_d {
            let wb = o * in_d;
            let wrow = &w[wb..wb + in_d];
            let bo = b[o];
            for lane in 0..lanes {
                let t = tb + lane;
                let acc = bo + dot_f32(&x[t * in_d..(t + 1) * in_d], wrow);
                let v = match act { 1 => acc.max(0.0), 2 => silu(acc), _ => acc };
                if add_res { y[t * out_d + o] += v; } else { y[t * out_d + o] = v; }
            }
        }
        tb += 8;
    }
}

/// Single unified declarative tensor graph runner (`Conv1dSiluLn`, `ResLnDwConvSwiGlu`, `LinearAct`, `LnLinearArgmax`).
/// Returns `(output_buf, t_out, out_dim)`.
pub fn run_graph(
    tensors: &[Vec<f32>],
    ops: &[K12GraphOp],
    x_in: &[f32],
    t_in: usize,
    mut layout_cf: bool,
) -> Result<(Vec<f32>, usize, usize), String> {
    let mut buf = x_in.to_vec();
    let mut t_cur = t_in;
    let mut cur_d = if !layout_cf && t_in > 0 { buf.len() / t_in } else { 0 };
    let get_t = |idx: usize| tensors.get(idx).ok_or_else(|| format!("graph_tensor_oob:{idx}"));
    for op in ops {
        match *op {
            K12GraphOp::Conv1dSiluLn { c_in, c_out, k, stride, pad, w, b, ln_w, ln_b } => {
                if t_cur < k { return Ok((Vec::new(), 0, 0)); }
                let wt = get_t(w)?; let bt = get_t(b)?;
                let lw = get_t(ln_w)?; let lb = get_t(ln_b)?;
                let t_out = (t_cur + 2 * pad - k) / stride + 1;
                let mut out = vec![0.0f32; t_out * c_out];
                for t in 0..t_out {
                    let ti0 = (t as isize) * (stride as isize) - (pad as isize);
                    let row = &mut out[t * c_out..(t + 1) * c_out];
                    for oc in 0..c_out {
                        let mut acc = bt[oc];
                        let wbase = oc * c_in * k;
                        if layout_cf {
                            for ic in 0..c_in {
                                let ibase = ic * t_cur;
                                let iw = wbase + ic * k;
                                for kk in 0..k {
                                    let ti = ti0 + kk as isize;
                                    if ti >= 0 && (ti as usize) < t_cur {
                                        acc += buf[ibase + ti as usize] * wt[iw + kk];
                                    }
                                }
                            }
                        } else {
                            for kk in 0..k {
                                let ti = ti0 + kk as isize;
                                if ti >= 0 && (ti as usize) < t_cur {
                                    let src = &buf[(ti as usize) * c_in..(ti as usize + 1) * c_in];
                                    for ic in 0..c_in {
                                        acc += src[ic] * wt[wbase + ic * k + kk];
                                    }
                                }
                            }
                        }
                        row[oc] = silu(acc);
                    }
                    layernorm_row(row, lw, lb);
                }
                buf = out;
                t_cur = t_out;
                cur_d = c_out;
                layout_cf = false;
            }
            K12GraphOp::ResLnDwConvSwiGlu { d, k, dil, ln_w, ln_b, dw_w, dw_b, w_up, b_up, w_dn, b_dn } => {
                if cur_d != 0 && cur_d != d { return Err(format!("graph_blk_dim:{cur_d}!={d}")); }
                let lw = get_t(ln_w)?; let lb = get_t(ln_b)?;
                let dw = get_t(dw_w)?; let db = get_t(dw_b)?;
                let wu = get_t(w_up)?; let bu = get_t(b_up)?;
                let wd = get_t(w_dn)?; let bd = get_t(b_dn)?;
                let pad = ((k - 1) / 2) as isize * (dil as isize);
                let mut normed = vec![0.0f32; t_cur * d];
                let mut dw_out = vec![0.0f32; t_cur * d];
                for t in 0..t_cur {
                    let dst = &mut normed[t * d..(t + 1) * d];
                    dst.copy_from_slice(&buf[t * d..(t + 1) * d]);
                    layernorm_row(dst, lw, lb);
                }
                for t in 0..t_cur {
                    let dst = &mut dw_out[t * d..(t + 1) * d];
                    for c in 0..d {
                        let mut acc = db[c];
                        let wb = c * k;
                        for kk in 0..k {
                            let ti = (t as isize) - pad + (kk as isize) * (dil as isize);
                            if ti >= 0 && (ti as usize) < t_cur {
                                acc += normed[(ti as usize) * d + c] * dw[wb + kk];
                            }
                        }
                        dst[c] = acc;
                    }
                }
                let mut uv = vec![0.0f32; t_cur * d * 2];
                matmul_tiled8_add(&dw_out, wu, bu, &mut uv, t_cur, d, d * 2, 0, false);
                let mut mid = vec![0.0f32; t_cur * d];
                for t in 0..t_cur {
                    let uvr = &uv[t * d * 2..(t + 1) * d * 2];
                    let mr = &mut mid[t * d..(t + 1) * d];
                    for c in 0..d { mr[c] = silu(uvr[c]) * uvr[d + c]; }
                }
                matmul_tiled8_add(&mid, wd, bd, &mut buf, t_cur, d, d, 0, true);
                cur_d = d;
            }
            K12GraphOp::LinearAct { in_d, out_d, act, w, b } => {
                if cur_d != 0 && cur_d != in_d { return Err(format!("graph_dim:{cur_d}!={in_d}")); }
                let wt = get_t(w)?; let bt = get_t(b)?;
                let mut out = vec![0.0f32; t_cur * out_d];
                matmul_tiled8_add(&buf, wt, bt, &mut out, t_cur, in_d, out_d, act, false);
                buf = out;
                cur_d = out_d;
            }
            K12GraphOp::LnLinearArgmax { d, vocab, ln_w, ln_b, w, b } => {
                let lw = get_t(ln_w)?; let lb = get_t(ln_b)?;
                let wt = get_t(w)?; let bt = get_t(b)?;
                let mut hn = vec![0.0f32; t_cur * d];
                for t in 0..t_cur {
                    let dst = &mut hn[t * d..(t + 1) * d];
                    dst.copy_from_slice(&buf[t * d..(t + 1) * d]);
                    layernorm_row(dst, lw, lb);
                }
                let mut logits = vec![0.0f32; t_cur * vocab];
                matmul_tiled8_add(&hn, wt, bt, &mut logits, t_cur, d, vocab, 0, false);
                return Ok((logits, t_cur, vocab));
            }
        }
    }
    Ok((buf, t_cur, cur_d))
}

#[allow(dead_code)]
pub fn run_k12_linear_graph(tensors: &[Vec<f32>], ops: &[K12GraphOp], x_in: &[f32], t_in: usize) -> Result<Vec<f32>, String> {
    let (out, _, _) = run_graph(tensors, ops, x_in, t_in, false)?;
    Ok(out)
}

pub fn run_graph_features(tensors: &[Vec<f32>], ops: &[K12GraphOp], x_in: &[f32], t_in: usize) -> Result<(Vec<f32>, usize), String> {
    let (out, _, d) = run_graph(tensors, ops, x_in, t_in, false)?;
    Ok((out, d))
}



// ============================================================================
// K12_MICRO_ASR_V1: 100% Pure-Rust Zero-ORT (<500 KB Q4_G32) Speech-to-Text
// ============================================================================
const MICRO_VOCAB: [&str; 29] = [
    "", " ", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
    "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "'",
];

pub struct K12MicroAsr {
    pub d: usize,
    pub n_blocks: usize,
    pub vocab: usize,
    pub tensors: Vec<Vec<f32>>,
}

fn read_k12m_tensor(bytes: &[u8], off: &mut usize, expected: usize) -> Result<Vec<f32>, String> {
    if *off + 5 > bytes.len() { return Err("k12m_eof_hdr".into()); }
    let kind = bytes[*off];
    let n_elems = read_u32_le(bytes, *off + 1) as usize;
    *off += 5;
    if n_elems != expected {
        return Err(format!("k12m_shape_mismatch:{n_elems}!={expected}"));
    }
    match kind {
        0 => {
            let need = n_elems * 2;
            if *off + need > bytes.len() { return Err("k12m_eof_f16".into()); }
            let mut out = Vec::with_capacity(n_elems);
            for i in 0..n_elems {
                out.push(crate::llm::f16_to_f32(read_u16_le(bytes, *off + i * 2)));
            }
            *off += need;
            Ok(out)
        }
        1 => {
            if n_elems % 32 != 0 { return Err("k12m_q4_align".into()); }
            let groups = n_elems / 32;
            let need = groups * 18;
            if *off + need > bytes.len() { return Err("k12m_eof_q4".into()); }
            let mut out = vec![0.0f32; n_elems];
            for g in 0..groups {
                let go = *off + g * 18;
                let sc = crate::llm::f16_to_f32(read_u16_le(bytes, go));
                let base = g * 32;
                for j in 0..16 {
                    let b = bytes[go + 2 + j];
                    out[base + j * 2] = ((b & 0x0f) as i32 - 8) as f32 * sc;
                    out[base + j * 2 + 1] = (((b >> 4) & 0x0f) as i32 - 8) as f32 * sc;
                }
            }
            *off += need;
            Ok(out)
        }
        _ => Err(format!("k12m_bad_kind:{kind}")),
    }
}

#[inline]
fn silu(x: f32) -> f32 { x / (1.0 + (-x).exp()) }

fn layernorm_row(x: &mut [f32], w: &[f32], b: &[f32]) {
    let d = x.len();
    let mut mean = 0.0f32;
    for &v in x.iter() { mean += v; }
    mean /= d as f32;
    let mut var = 0.0f32;
    for &v in x.iter() { let dv = v - mean; var += dv * dv; }
    let inv = 1.0 / ((var / d as f32) + 1e-5).sqrt();
    for i in 0..d { x[i] = (x[i] - mean) * inv * w[i] + b[i]; }
}

impl K12MicroAsr {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 || &bytes[0..4] != b"K12M" {
            return Err("k12m_bad_magic".into());
        }
        let ver = read_u32_le(bytes, 4);
        if ver != 1 { return Err(format!("k12m_bad_ver:{ver}")); }
        let d = read_u16_le(bytes, 8) as usize;
        let n_blocks = read_u16_le(bytes, 10) as usize;
        let vocab = read_u16_le(bytes, 12) as usize;
        let mut off = 16usize;
        let mut tensors = Vec::with_capacity(12 + n_blocks * 8);
        tensors.push(read_k12m_tensor(bytes, &mut off, d * 80 * 5)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d * d * 5)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        for _ in 0..n_blocks {
            tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d * 15)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d * 2 * d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d * 2)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d * d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        }
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, vocab * d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, vocab)?);
        Ok(Self { d, n_blocks, vocab, tensors })
    }

    pub fn default_ops(&self) -> Vec<K12GraphOp> {
        let mut ops = Vec::with_capacity(3 + self.n_blocks);
        ops.push(K12GraphOp::Conv1dSiluLn { c_in: 80, c_out: self.d, k: 5, stride: 2, pad: 2, w: 0, b: 1, ln_w: 2, ln_b: 3 });
        ops.push(K12GraphOp::Conv1dSiluLn { c_in: self.d, c_out: self.d, k: 5, stride: 2, pad: 2, w: 4, b: 5, ln_w: 6, ln_b: 7 });
        for i in 0..self.n_blocks {
            let b = 8 + i * 8;
            let dil = if i % 2 == 0 { 1 } else { 2 };
            ops.push(K12GraphOp::ResLnDwConvSwiGlu {
                d: self.d, k: 15, dil, ln_w: b, ln_b: b + 1, dw_w: b + 2, dw_b: b + 3,
                w_up: b + 4, b_up: b + 5, w_dn: b + 6, b_dn: b + 7,
            });
        }
        let h = 8 + self.n_blocks * 8;
        ops.push(K12GraphOp::LnLinearArgmax { d: self.d, vocab: self.vocab, ln_w: h, ln_b: h + 1, w: h + 2, b: h + 3 });
        ops
    }

    #[allow(dead_code)]
    pub fn run_graph_logits(tensors: &[Vec<f32>], ops: &[K12GraphOp], mel: &[f32], t_in: usize) -> Result<(Vec<f32>, usize, usize), String> {
        run_graph(tensors, ops, mel, t_in, true)
    }

    #[allow(dead_code)]
    pub fn run_graph_greedy(tensors: &[Vec<f32>], ops: &[K12GraphOp], mel: &[f32], t_in: usize) -> Result<Vec<usize>, String> {
        let (logits, t_out, vocab) = run_graph(tensors, ops, mel, t_in, true)?;
        let mut ids = Vec::with_capacity(t_out);
        for t in 0..t_out {
            let row = &logits[t * vocab..(t + 1) * vocab];
            let mut best_i = 0usize;
            let mut best_v = f32::NEG_INFINITY;
            for (i, &v) in row.iter().enumerate() { if v > best_v { best_v = v; best_i = i; } }
            ids.push(best_i);
        }
        Ok(ids)
    }

    #[allow(dead_code)]
    pub fn forward_greedy(&self, mel: &[f32], t_in: usize) -> Vec<usize> {
        Self::run_graph_greedy(&self.tensors, &self.default_ops(), mel, t_in).unwrap_or_default()
    }

    pub fn load_from_fabric(fab: &GridFabric) -> Result<Self, String> {
        let mut raw = Vec::new();
        for idx in 0..256usize {
            let key = format!("vc12_micro_asr_{idx:03}");
            match fab.blobs.get(&key) {
                Some(chunk) => raw.extend_from_slice(chunk),
                None => break,
            }
        }
        if raw.is_empty() {
            return Err("k12_micro_asr_blob_not_found".into());
        }
        Self::from_bytes(&raw)
    }

    pub fn load_default() -> Result<(Self, PathBuf), String> {
        let mut cands = Vec::<PathBuf>::new();
        if let Ok(p) = std::env::var("K12_MICRO_ASR_PATH") {
            if !p.trim().is_empty() { cands.push(PathBuf::from(p)); }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                cands.push(PathBuf::from(home).join("k12/models/k12_micro_asr_q4.k12m"));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(d) = exe.parent() {
                cands.push(d.join("models/k12_micro_asr_q4.k12m"));
                cands.push(d.join("../models/k12_micro_asr_q4.k12m"));
            }
        }
        cands.push(PathBuf::from("/opt/k12-pure/models/k12_micro_asr_q4.k12m"));
        for p in cands {
            if p.exists() {
                let raw = fs::read(&p).map_err(|e| format!("k12m_read:{e}"))?;
                return Ok((Self::from_bytes(&raw)?, p));
            }
        }
        Err("k12_micro_asr_q4_not_found".into())
    }
}

fn ctc_collapse_micro(ids: &[usize]) -> String {
    let mut s = String::new();
    let mut prev = usize::MAX;
    for &id in ids {
        if id != prev && id != 0 && id < MICRO_VOCAB.len() {
            s.push_str(MICRO_VOCAB[id]);
        }
        prev = id;
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn ground_micro_via_grids(fab: &mut GridFabric, raw: &str, ctx: &str) -> String {
    if raw.trim().is_empty() { return String::new(); }
    if let Ok(GridVal::Map(m)) = fab.call_grid("VC12_MICRO", "ground-micro-text", &[GridVal::Str(raw.to_string()), GridVal::Str(ctx.to_string())]) {
        if let Some(t) = m.get("text").map(|v| v.as_str_owned()) {
            if !t.trim().is_empty() { return t; }
        }
    }
    raw.to_string()
}



pub fn transcribe_micro_pcm(pcm: &[f32], fab: &mut GridFabric, ctx_text: &str) -> Result<SttResult, String> {
    let t0 = Instant::now();
    let model = match K12MicroAsr::load_from_fabric(fab) {
        Ok(m) => m,
        Err(_) => K12MicroAsr::load_default()?.0,
    };
    let frame_s = 0.04f64;
    let windows = build_silence_chunk_windows(pcm);
    let num_chunks = windows.len();
    let lex = build_micro_lexicon(fab, ctx_text);
    let use_greedy_only = std::env::var("K12_MICRO_GREEDY").ok().as_deref() == Some("1");
    let ops = fab
        .call_grid("VC12_MICRO", "asr-graph-spec", &[])
        .ok()
        .and_then(|gv| parse_k12_graph_ops(&gv).ok())
        .unwrap_or_else(|| model.default_ops());

    let run_one = |ws: usize, we: usize, dh: usize, dt: usize| -> Result<(f64, usize, usize, Vec<f32>, usize), String> {
        let (mel, frames, feat_len) = compute_nemo80_mel(&pcm[ws..we]);
        let (lg, t_out, v) = run_graph(&model.tensors, &ops, &mel, frames, true)?;
        let valid_t = ((((feat_len + 4 - 5) / 2 + 1) + 4 - 5) / 2 + 1).min(t_out);
        let st = (dh * 2).min(valid_t);
        let en = valid_t.saturating_sub(dt * 2).max(st);
        Ok(((ws as f64) / 16_000.0, st, en, lg, v.max(1)))
    };

    let chunk_outs: Vec<(f64, usize, usize, Vec<f32>, usize)> = if windows.len() >= 2 {
        let mut results: Vec<Result<_, String>> = Vec::with_capacity(windows.len());
        let max_thr = windows.len().min(4);
        for batch in windows.chunks(max_thr) {
            let batch_res = std::thread::scope(|s| {
                let handles: Vec<_> = batch
                    .iter()
                    .map(|&(ws, we, dh, dt)| s.spawn(move || run_one(ws, we, dh, dt)))
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("asr_thread_panic".into()))).collect::<Vec<_>>()
            });
            results.extend(batch_res);
        }
        results.into_iter().collect::<Result<Vec<_>, String>>()?
    } else {
        windows.iter().map(|&(ws, we, dh, dt)| run_one(ws, we, dh, dt)).collect::<Result<Vec<_>, String>>()?
    };

    let mut vocab_seen = model.vocab;
    let mut timeline: Vec<(f64, usize, Vec<f32>)> = Vec::new();
    for (base_s, st, en, lg, v) in chunk_outs {
        vocab_seen = v;
        for i in st..en {
            let row = lg[i * v..(i + 1) * v].to_vec();
            let mut bi = 0usize;
            let mut bv = f32::NEG_INFINITY;
            for (k, &val) in row.iter().enumerate() { if val > bv { bv = val; bi = k; } }
            timeline.push((base_s + (i as f64) * frame_s, bi, row));
        }
    }
    let audio_sec = (pcm.len() as f64) / 16_000.0;
    let mut groups: Vec<(f64, f64, Vec<usize>, Vec<f32>)> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut cur_lg: Vec<f32> = Vec::new();
    let mut seg_start = 0.0f64;
    let mut seg_last = 0.0f64;
    let mut blank_run = 0usize;
    for (ts, id, lv) in timeline {
        if id == 0 {
            blank_run += 1;
            if !cur.is_empty() && ((blank_run >= 20 && (ts - seg_start) >= 3.0) || (ts - seg_start) >= 15.0) {
                groups.push((seg_start, (seg_last + frame_s).min(audio_sec), std::mem::take(&mut cur), std::mem::take(&mut cur_lg)));
                blank_run = 0;
            }
        } else {
            if cur.is_empty() { seg_start = ts; }
            else if (ts - seg_start) >= 15.0 {
                groups.push((seg_start, (seg_last + frame_s).min(audio_sec), std::mem::take(&mut cur), std::mem::take(&mut cur_lg)));
                seg_start = ts;
            }
            cur.push(id);
            cur_lg.extend_from_slice(&lv);
            seg_last = ts;
            blank_run = 0;
        }
    }
    if !cur.is_empty() { groups.push((seg_start, (seg_last + frame_s).min(audio_sec), cur, cur_lg)); }
    let mut segments = Vec::with_capacity(groups.len());
    let mut texts = Vec::with_capacity(groups.len());
    let mut raws = Vec::with_capacity(groups.len());
    for (ss, se, g_ids, g_lg) in groups {
        let raw_tr = if !use_greedy_only && !g_lg.is_empty() && vocab_seen > 1 {
            ctc_prefix_beam_decode(&g_lg, g_lg.len() / vocab_seen, vocab_seen, 8, &lex, 1.4)
        } else {
            ctc_collapse_micro(&g_ids)
        };
        if !raw_tr.is_empty() {
            let gr = ground_micro_via_grids(fab, &raw_tr, ctx_text);
            raws.push(raw_tr);
            texts.push(gr.clone());
            segments.push(TranscriptSegment { start_s: ss, end_s: se.max(ss + frame_s), text: gr });
        }
    }
    let elapsed_ms = t0.elapsed().as_millis() as i64;
    let rtf_x = if elapsed_ms > 0 { audio_sec / ((elapsed_ms as f64) / 1000.0) } else { 0.0 };
    Ok(SttResult {
        text: texts.join(" "),
        raw_text: raws.join(" "),
        segments,
        audio_sec: (audio_sec * 100.0).round() / 100.0,
        elapsed_ms,
        rtf_x: (rtf_x * 10.0).round() / 10.0,
        chunks: num_chunks.max(1),
    })
}


pub fn transcribe_media_with_engine(input: &str, engine: &str, fab: &mut GridFabric) -> Result<(SttResult, &'static str), String> {
    let inp = input.trim();
    let t_cap = Instant::now();
    let (pcm, ctx_text) = if inp.starts_with("http://") || inp.starts_with("https://") {
        let mut media_url = inp.to_string();
        let mut ctx = String::new();
        let mut direct_tx = String::new();
        let mut resolved = false;
        if !is_direct_media_url(inp) {
            if let Ok(GridVal::Map(rm)) = fab.call_grid("VC12", "resolve-media-url", &[GridVal::Str(inp.to_string())]) {
                let au = rm.get("audio_url").map(|v| v.as_str_owned()).unwrap_or_default();
                let vu = rm.get("url").map(|v| v.as_str_owned()).unwrap_or_default();
                if !au.is_empty() { media_url = au; resolved = true; }
                else if !vu.is_empty() { media_url = vu; resolved = true; }
                else { media_url.clear(); }
                ctx = rm.get("caption").map(|v| v.as_str_owned()).unwrap_or_default();
                direct_tx = rm.get("transcript_direct").map(|v| v.as_str_owned()).unwrap_or_default();
            }
        }
        let try_dec = if !media_url.is_empty() && (resolved || is_direct_media_url(&media_url) || direct_tx.is_empty()) {
            decode_media_pcm16k(&media_url)
        } else {
            None
        };
        match try_dec {
            Some((p, _)) => (p, ctx),
            None if !direct_tx.trim().is_empty() => {
                let dt = direct_tx.trim().to_string();
                let ms = t_cap.elapsed().as_millis() as i64;
                return Ok((SttResult {
                    text: dt.clone(),
                    raw_text: dt.clone(),
                    segments: vec![TranscriptSegment { start_s: 0.0, end_s: 0.0, text: dt }],
                    audio_sec: 0.0,
                    elapsed_ms: ms,
                    rtf_x: 0.0,
                    chunks: 1,
                }, "k12_timedtext_captions"));
            }
            None => return Err("media_decode_failed".to_string()),
        }
    } else {
        (decode_audio_file_pcm16k(Path::new(inp))?, String::new())
    };
    #[cfg(not(k12_zero_ort))]
    match engine {
        "micro" => Ok((transcribe_micro_pcm(&pcm, fab, &ctx_text)?, "k12_micro_asr_v1_zero_ort")),
        "parakeet" => {
            let mut warm = WarmVoiceEngine::open()?;
            Ok((transcribe_parakeet_ctc_timed(&mut warm, &pcm, fab, &ctx_text)?, "parakeet_ctc_110m_ort"))
        }
        _ => {
            if let Ok(mut warm) = WarmVoiceEngine::open() {
                Ok((transcribe_parakeet_ctc_timed(&mut warm, &pcm, fab, &ctx_text)?, "parakeet_ctc_110m_ort"))
            } else {
                Ok((transcribe_micro_pcm(&pcm, fab, &ctx_text)?, "k12_micro_asr_v1_zero_ort"))
            }
        }
    }
    #[cfg(k12_zero_ort)]
    match engine {
        "parakeet" => Err("zero_ort_build_no_parakeet".into()),
        _ => Ok((transcribe_micro_pcm(&pcm, fab, &ctx_text)?, "k12_micro_asr_v1_zero_ort")),
    }
}


// K12_MICRO_TTS_V1: Zero-ORT (~156 KB Q4_G32) Pure-Rust Text-to-Speech
// Uses K12GraphRunner (VC12_MICRO::tts-graph-spec) + Griffin-Lim mel->PCM16k.
// ============================================================================
const TTS_VOCAB: [char; 32] = [
    ' ', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
    'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '\'', '.', ',', '?', '!',
];


pub struct K12MicroTts {
    #[allow(dead_code)]
    pub in_d: usize,
    #[allow(dead_code)]
    pub d: usize,
    #[allow(dead_code)]
    pub n_blocks: usize,
    pub n_mels: usize,
    pub tensors: Vec<Vec<f32>>,
}

impl K12MicroTts {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 || &bytes[0..4] != b"K12T" {
            return Err("k12t_bad_magic".into());
        }
        let ver = read_u32_le(bytes, 4);
        if ver != 1 { return Err(format!("k12t_bad_ver:{ver}")); }
        let in_d = read_u16_le(bytes, 8) as usize;
        let d = read_u16_le(bytes, 10) as usize;
        let n_blocks = read_u16_le(bytes, 12) as usize;
        let n_mels = read_u16_le(bytes, 14) as usize;
        let mut off = 16usize;
        let mut tensors = Vec::with_capacity(4 + n_blocks * 8);
        tensors.push(read_k12m_tensor(bytes, &mut off, d * in_d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        for _ in 0..n_blocks {
            tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d * 9)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d * 2 * d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d * 2)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d * d)?);
            tensors.push(read_k12m_tensor(bytes, &mut off, d)?);
        }
        tensors.push(read_k12m_tensor(bytes, &mut off, n_mels * d)?);
        tensors.push(read_k12m_tensor(bytes, &mut off, n_mels)?);
        Ok(Self { in_d, d, n_blocks, n_mels, tensors })
    }

    pub fn load_from_fabric(fab: &GridFabric) -> Result<Self, String> {
        let mut raw = Vec::new();
        for idx in 0..128usize {
            let key = format!("vc12_micro_tts_{idx:03}");
            match fab.blobs.get(&key) {
                Some(ch) => raw.extend_from_slice(ch),
                None => break,
            }
        }
        if raw.is_empty() { return Err("k12_micro_tts_blob_not_found".into()); }
        Self::from_bytes(&raw)
    }

    pub fn load_default() -> Result<Self, String> {
        let mut cands = Vec::<PathBuf>::new();
        if let Ok(p) = std::env::var("K12_MICRO_TTS_PATH") {
            if !p.trim().is_empty() { cands.push(PathBuf::from(p)); }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                cands.push(PathBuf::from(home).join("k12/models/k12_micro_tts_q4.k12m"));
            }
        }
        cands.push(PathBuf::from("/opt/k12-pure/models/k12_micro_tts_q4.k12m"));
        for p in cands {
            if p.exists() {
                let raw = fs::read(&p).map_err(|e| format!("k12t_read:{e}"))?;
                return Self::from_bytes(&raw);
            }
        }
        Err("k12_micro_tts_q4_not_found".into())
    }

    pub fn encode_text_frames(text: &str) -> (Vec<f32>, usize) {
        let is_vowel = |c: char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
        let mut cleaned = String::new();
        let mut prev_sp = true;
        for ch in text.to_ascii_lowercase().chars() {
            let mc = if TTS_VOCAB.contains(&ch) { ch }
                else if matches!(ch, '-' | ';' | ':' | '"' | '(' | ')') { ' ' }
                else { continue };
            if mc == ' ' {
                if !prev_sp { cleaned.push(' '); prev_sp = true; }
            } else {
                cleaned.push(mc);
                prev_sp = false;
            }
        }
        let tx = cleaned.trim();
        let chars: Vec<char> = if tx.is_empty() { vec![' '] } else { tx.chars().collect() };
        let durs: Vec<usize> = chars.iter().map(|&c| {
            if is_vowel(c) { 7 } else if c == ' ' { 4 } else if c == ',' { 10 } else if matches!(c, '.' | '?' | '!') { 16 } else { 5 }
        }).collect();
        let total_t: usize = durs.iter().sum();
        let mut out = vec![0.0f32; total_t * 36];
        let mut t = 0usize;
        for (&ch, &dur) in chars.iter().zip(durs.iter()) {
            let cid = TTS_VOCAB.iter().position(|&x| x == ch).unwrap_or(0);
            let v_f = if is_vowel(ch) { 1.0f32 } else { 0.0f32 };
            for p in 0..dur {
                let frac = (p as f32) / (dur.saturating_sub(1).max(1) as f32);
                let row = &mut out[t * 36..(t + 1) * 36];
                row[cid] = 1.0;
                row[32] = frac;
                row[33] = (std::f32::consts::PI * frac).sin();
                row[34] = (std::f32::consts::PI * frac).cos();
                row[35] = v_f;
                t += 1;
            }
        }
        (out, total_t)
    }

    pub fn synthesize_with_ops(&self, text: &str, ops: &[K12GraphOp], gl_iters: usize) -> Result<Vec<f32>, String> {
        let (x_in, frames) = Self::encode_text_frames(text);
        let (mel_tf, out_d) = run_graph_features(&self.tensors, ops, &x_in, frames)?;
        if out_d != self.n_mels || frames == 0 {
            return Err(format!("tts_out_shape:{out_d}!={}", self.n_mels));
        }
        let mut mel_80t = vec![0.0f32; self.n_mels * frames];
        for t in 0..frames {
            for m in 0..self.n_mels {
                mel_80t[m * frames + t] = mel_tf[t * self.n_mels + m];
            }
        }
        Ok(synth_mel80_griffin_lim(&mel_80t, frames, gl_iters))
    }
}

pub fn synthesize_micro_tts_wav(text: &str, fab: &mut GridFabric) -> Result<(Vec<u8>, f64, i64, f64), String> {
    let t0 = Instant::now();
    let model = match K12MicroTts::load_from_fabric(fab) {
        Ok(m) => m,
        Err(_) => K12MicroTts::load_default()?,
    };
    let gv = fab.call_grid("VC12_MICRO", "tts-graph-spec", &[])?;
    let ops = parse_k12_graph_ops(&gv)?;
    let pcm = model.synthesize_with_ops(text, &ops, 32)?;
    let audio_sec = (pcm.len() as f64) / 16_000.0;
    let wav = encode_wav_pcm16(&pcm, 16_000);
    let elapsed_ms = t0.elapsed().as_millis() as i64;
    let rtf_x = if elapsed_ms > 0 { audio_sec / ((elapsed_ms as f64) / 1000.0) } else { 0.0 };
    Ok((wav, (audio_sec * 100.0).round() / 100.0, elapsed_ms, (rtf_x * 10.0).round() / 10.0))
}


// ============================================================================
// Zero-ffprobe Pure-Rust Container Inspector (`smear` primitive)
// Supports WAV (RIFF/WAVE), MP4/MOV/M4A (ISO BMFF), MKV/WebM (EBML), MP3.
// ============================================================================
fn read_u32_be(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn read_u64_be(b: &[u8], o: usize) -> u64 {
    u64::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7]])
}

fn scan_mp4_codecs(buf: &[u8], out: &mut Vec<String>) {
    const KNOWN: [&[u8; 4]; 10] = [
        b"avc1", b"avc3", b"hvc1", b"hev1", b"mp4a", b"Opus", b"vp09", b"av01", b"apcn", b"apch",
    ];
    let mut off = 0usize;
    let mut steps = 0usize;
    while off + 8 <= buf.len() && steps < 4096 {
        steps += 1;
        let sz32 = read_u32_be(buf, off) as usize;
        let btype = &buf[off + 4..off + 8];
        let (hdr, sz) = if sz32 == 1 {
            if off + 16 > buf.len() { break; }
            let sz64 = read_u64_be(buf, off + 8) as usize;
            (16usize, sz64)
        } else if sz32 == 0 {
            (8usize, buf.len() - off)
        } else {
            (8usize, sz32)
        };
        if sz < hdr || off.saturating_add(sz) > buf.len() { break; }
        let payload = &buf[off + hdr..off + sz];
        if btype == b"moov" || btype == b"trak" || btype == b"mdia" || btype == b"minf" || btype == b"stbl" {
            scan_mp4_codecs(payload, out);
        } else if btype == b"stsd" && payload.len() >= 16 {
            let mut so = 8usize;
            while so + 8 <= payload.len() {
                let ssz = read_u32_be(payload, so) as usize;
                let stp = &payload[so + 4..so + 8];
                if ssz < 8 || so.saturating_add(ssz) > payload.len() { break; }
                if KNOWN.iter().any(|k| k.as_slice() == stp) {
                    let s = String::from_utf8_lossy(stp).into_owned();
                    if !out.contains(&s) { out.push(s); }
                }
                so += ssz;
            }
        }
        off += sz;
    }
}

fn find_mp4_duration_s(buf: &[u8]) -> f64 {
    let mut off = 0usize;
    let mut steps = 0usize;
    while off + 8 <= buf.len() && steps < 4096 {
        steps += 1;
        let sz32 = read_u32_be(buf, off) as usize;
        let btype = &buf[off + 4..off + 8];
        let (hdr, sz) = if sz32 == 1 {
            if off + 16 > buf.len() { break; }
            (16usize, read_u64_be(buf, off + 8) as usize)
        } else if sz32 == 0 {
            (8usize, buf.len() - off)
        } else {
            (8usize, sz32)
        };
        if sz < hdr || off.saturating_add(sz) > buf.len() { break; }
        let payload = &buf[off + hdr..off + sz];
        if btype == b"moov" {
            let d = find_mp4_duration_s(payload);
            if d > 0.0 { return d; }
        } else if btype == b"mvhd" && payload.len() >= 20 {
            let ver = payload[0];
            if ver == 0 && payload.len() >= 20 {
                let ts = read_u32_be(payload, 12) as f64;
                let dur = read_u32_be(payload, 16) as f64;
                if ts > 0.0 { return dur / ts; }
            } else if ver == 1 && payload.len() >= 32 {
                let ts = read_u32_be(payload, 20) as f64;
                let dur = read_u64_be(payload, 24) as f64;
                if ts > 0.0 { return dur / ts; }
            }
        }
        off += sz;
    }
    0.0
}

pub fn probe_media_bytes(raw: &[u8], total_bytes: u64) -> Result<String, String> {
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(true));
    m.insert("zero_ffprobe".into(), GridVal::Bool(true));
    m.insert("bytes".into(), GridVal::Int(total_bytes as i64));
    let mut codecs: Vec<String> = Vec::new();
    if raw.len() >= 12 && &raw[0..4] == b"RIFF" && &raw[8..12] == b"WAVE" {
        let mut pos = 12usize;
        let (mut sr, mut ch, mut bps, mut data_sz) = (0u32, 0u16, 0u16, 0u32);
        while pos + 8 <= raw.len() {
            let id = &raw[pos..pos + 4];
            let sz = read_u32_le(raw, pos + 4) as usize;
            pos += 8;
            if id == b"fmt " && sz >= 16 && pos + 16 <= raw.len() {
                ch = read_u16_le(raw, pos + 2);
                sr = read_u32_le(raw, pos + 4);
                bps = read_u16_le(raw, pos + 14);
                codecs.push(format!("pcm_s{bps}le"));
            } else if id == b"data" {
                data_sz = sz as u32;
                break;
            }
            if let Some(nxt) = pos.checked_add(sz + (sz & 1)) { pos = nxt; } else { break; }
        }
        let byte_rate = (sr as u64) * (ch as u64) * ((bps.max(8) / 8) as u64);
        let dur = if byte_rate > 0 { (data_sz as f64) / (byte_rate as f64) } else { 0.0 };
        m.insert("format".into(), GridVal::Str("wav".into()));
        m.insert("brand".into(), GridVal::Str("WAVE".into()));
        m.insert("sample_rate".into(), GridVal::Int(sr as i64));
        m.insert("channels".into(), GridVal::Int(ch as i64));
        m.insert("duration_s".into(), GridVal::Float((dur * 1000.0).round() / 1000.0));
    } else if raw.len() >= 12 && &raw[4..8] == b"ftyp" {
        let brand = String::from_utf8_lossy(&raw[8..12]).trim().to_string();
        let dur = find_mp4_duration_s(raw);
        scan_mp4_codecs(raw, &mut codecs);
        let fmt = if brand == "qt" { "mov" } else if brand.starts_with("M4A") { "m4a" } else { "mp4" };
        m.insert("format".into(), GridVal::Str(fmt.into()));
        m.insert("brand".into(), GridVal::Str(brand));
        m.insert("duration_s".into(), GridVal::Float((dur * 1000.0).round() / 1000.0));
    } else if raw.len() >= 4 && raw[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        let head = &raw[..raw.len().min(512)];
        let is_webm = head.windows(4).any(|w| w == b"webm");
        let fmt = if is_webm { "webm" } else { "mkv" };
        m.insert("format".into(), GridVal::Str(fmt.into()));
        m.insert("brand".into(), GridVal::Str(fmt.into()));
    } else if raw.len() >= 3 && (&raw[0..3] == b"ID3" || (raw[0] == 0xFF && (raw[1] & 0xE0) == 0xE0)) {
        m.insert("format".into(), GridVal::Str("mp3".into()));
        m.insert("brand".into(), GridVal::Str(if &raw[0..3] == b"ID3" { "ID3" } else { "MPEG" }.into()));
        codecs.push("mp3".into());
    } else {
        return Err("unknown_media_container".into());
    }
    m.insert("codecs".into(), GridVal::list(codecs.into_iter().map(GridVal::Str).collect()));
    Ok(GridVal::map(m).to_json())
}

pub fn probe_media_container(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("probe_stat:{e}"))?;
    let total = meta.len();
    let mut f = fs::File::open(path).map_err(|e| format!("probe_open:{e}"))?;
    let cap = (total as usize).min(4 * 1024 * 1024);
    let mut buf = vec![0u8; cap];
    let n = f.read(&mut buf).map_err(|e| format!("probe_read:{e}"))?;
    buf.truncate(n);
    probe_media_bytes(&buf, total)
}

// ============================================================================
// Zero-ffmpeg Pure-Rust Lossless Media Trimmer (`smear` primitive)
// - WAV: frame-exact RIFF PCM slice.
// - MP4/MOV: lossless ISO BMFF `mvhd`/`tkhd` duration + `edts/elst` edit list
//   + `stco`/`co64` offset adjustment when `moov` precedes `mdat`.
// ============================================================================
fn write_u32_be(b: &mut [u8], o: usize, v: u32) {
    let bs = v.to_be_bytes();
    b[o..o + 4].copy_from_slice(&bs);
}
fn write_u64_be(b: &mut [u8], o: usize, v: u64) {
    let bs = v.to_be_bytes();
    b[o..o + 8].copy_from_slice(&bs);
}

fn find_mdhd_timescale(trak_payload: &[u8]) -> u32 {
    let mut off = 0usize;
    while off + 8 <= trak_payload.len() {
        let sz = read_u32_be(trak_payload, off) as usize;
        let bt = &trak_payload[off + 4..off + 8];
        if sz < 8 || off.saturating_add(sz) > trak_payload.len() { break; }
        let pl = &trak_payload[off + 8..off + sz];
        if bt == b"mdia" {
            let mut moff = 0usize;
            while moff + 8 <= pl.len() {
                let msz = read_u32_be(pl, moff) as usize;
                let mbt = &pl[moff + 4..moff + 8];
                if msz < 8 || moff.saturating_add(msz) > pl.len() { break; }
                let mpl = &pl[moff + 8..moff + msz];
                if mbt == b"mdhd" && mpl.len() >= 16 {
                    let ver = mpl[0];
                    if ver == 0 && mpl.len() >= 16 { return read_u32_be(mpl, 12); }
                    if ver == 1 && mpl.len() >= 24 { return read_u32_be(mpl, 20); }
                }
                moff += msz;
            }
        }
        off += sz;
    }
    0
}

fn patch_mp4_chunk_offsets(buf: &mut [u8], delta: i64) {
    let mut off = 0usize;
    while off + 8 <= buf.len() {
        let sz = read_u32_be(buf, off) as usize;
        if sz < 8 || off.saturating_add(sz) > buf.len() { break; }
        let bt = [buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]];
        if matches!(&bt, b"trak" | b"mdia" | b"minf" | b"stbl") {
            patch_mp4_chunk_offsets(&mut buf[off + 8..off + sz], delta);
        } else if &bt == b"stco" && sz >= 16 {
            let cnt = read_u32_be(buf, off + 12) as usize;
            let base = off + 16;
            for i in 0..cnt {
                let p = base + i * 4;
                if p + 4 > off + sz { break; }
                let cur = read_u32_be(buf, p) as i64;
                write_u32_be(buf, p, (cur + delta).max(0) as u32);
            }
        } else if &bt == b"co64" && sz >= 16 {
            let cnt = read_u32_be(buf, off + 12) as usize;
            let base = off + 16;
            for i in 0..cnt {
                let p = base + i * 8;
                if p + 8 > off + sz { break; }
                let cur = read_u64_be(buf, p) as i64;
                write_u64_be(buf, p, (cur + delta).max(0) as u64);
            }
        }
        off += sz;
    }
}

fn build_edts_elst_v0(seg_dur_mvhd: u32, media_time: i32) -> Vec<u8> {
    // edts (36 B) = 8B hdr + elst (28 B: 8B hdr + 4B ver/flags + 4B count=1 + 12B entry)
    let mut b = vec![0u8; 36];
    write_u32_be(&mut b, 0, 36);
    b[4..8].copy_from_slice(b"edts");
    write_u32_be(&mut b, 8, 28);
    b[12..16].copy_from_slice(b"elst");
    write_u32_be(&mut b, 16, 0); // ver=0 flags=0
    write_u32_be(&mut b, 20, 1); // entry_count=1
    write_u32_be(&mut b, 24, seg_dur_mvhd);
    b[28..32].copy_from_slice(&media_time.to_be_bytes());
    write_u32_be(&mut b, 32, 0x0001_0000); // media_rate = 1.0
    b
}

pub fn trim_media_lossless(in_path: &Path, out_path: &Path, start_s: f64, dur_s: f64) -> Result<String, String> {
    let t0 = Instant::now();
    let raw = fs::read(in_path).map_err(|e| format!("trim_read:{e}"))?;
    let in_bytes = raw.len();
    if raw.len() >= 12 && &raw[0..4] == b"RIFF" && &raw[8..12] == b"WAVE" {
        let mut pos = 12usize;
        let (mut ch, mut sr, mut bps, mut data_off, mut data_sz) = (0u16, 0u32, 0u16, 0usize, 0usize);
        while pos + 8 <= raw.len() {
            let id = &raw[pos..pos + 4];
            let sz = read_u32_le(&raw, pos + 4) as usize;
            pos += 8;
            if id == b"fmt " && sz >= 16 && pos + 16 <= raw.len() {
                ch = read_u16_le(&raw, pos + 2);
                sr = read_u32_le(&raw, pos + 4);
                bps = read_u16_le(&raw, pos + 14);
            } else if id == b"data" {
                data_off = pos;
                data_sz = sz.min(raw.len().saturating_sub(pos));
                break;
            }
            if let Some(nxt) = pos.checked_add(sz + (sz & 1)) { pos = nxt; } else { break; }
        }
        let frame_bytes = (ch.max(1) as usize) * ((bps.max(8) / 8) as usize);
        if sr == 0 || data_off == 0 || frame_bytes == 0 {
            return Err("trim_wav_bad_header".into());
        }
        let total_frames = data_sz / frame_bytes;
        let st_f = ((start_s.max(0.0) * sr as f64).round() as usize).min(total_frames);
        let req_f = if dur_s > 0.0 { (dur_s * sr as f64).round() as usize } else { total_frames.saturating_sub(st_f) };
        let en_f = st_f.saturating_add(req_f).min(total_frames);
        let slice = &raw[data_off + st_f * frame_bytes..data_off + en_f * frame_bytes];
        let mut out = Vec::with_capacity(44 + slice.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36u32 + slice.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&ch.to_le_bytes());
        out.extend_from_slice(&sr.to_le_bytes());
        out.extend_from_slice(&(sr * frame_bytes as u32).to_le_bytes());
        out.extend_from_slice(&(frame_bytes as u16).to_le_bytes());
        out.extend_from_slice(&bps.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(slice.len() as u32).to_le_bytes());
        out.extend_from_slice(slice);
        fs::write(out_path, &out).map_err(|e| format!("trim_write:{e}"))?;
        let out_dur = ((en_f - st_f) as f64) / (sr as f64);
        let ms = t0.elapsed().as_millis();
        return Ok(format!(
            "{{\"ok\":true,\"zero_ffmpeg\":true,\"format\":\"wav\",\"in_bytes\":{in_bytes},\"out_bytes\":{},\"start_s\":{:.3},\"duration_s\":{:.3},\"elapsed_ms\":{ms}}}",
            out.len(), (st_f as f64) / (sr as f64), out_dur
        ));
    }
    if raw.len() >= 12 && &raw[4..8] == b"ftyp" {
        let mut top_off = 0usize;
        let (mut moov_pos, mut moov_sz, mut mdat_pos) = (0usize, 0usize, usize::MAX);
        let mut found_moov = false;
        while top_off + 8 <= raw.len() {
            let sz32 = read_u32_be(&raw, top_off) as usize;
            let bt = &raw[top_off + 4..top_off + 8];
            let sz = if sz32 == 0 { raw.len() - top_off } else { sz32 };
            if sz < 8 || top_off.saturating_add(sz) > raw.len() { break; }
            if bt == b"moov" { moov_pos = top_off; moov_sz = sz; found_moov = true; }
            else if bt == b"mdat" && mdat_pos == usize::MAX { mdat_pos = top_off; }
            top_off += sz;
        }
        if !found_moov { return Err("trim_mp4_no_moov".into()); }
        let moov_pl = &raw[moov_pos + 8..moov_pos + moov_sz];
        let mut mvhd_ts = 0u32;
        let mut orig_dur_s = 0.0f64;
        let mut new_moov_children: Vec<u8> = Vec::with_capacity(moov_pl.len() + 128);
        // Pass 1: find mvhd timescale/duration
        let mut coff = 0usize;
        while coff + 8 <= moov_pl.len() {
            let csz = read_u32_be(moov_pl, coff) as usize;
            let cbt = &moov_pl[coff + 4..coff + 8];
            if csz < 8 || coff.saturating_add(csz) > moov_pl.len() { break; }
            if cbt == b"mvhd" && csz >= 28 {
                let ver = moov_pl[coff + 8];
                if ver == 0 {
                    mvhd_ts = read_u32_be(moov_pl, coff + 20);
                    if mvhd_ts > 0 { orig_dur_s = read_u32_be(moov_pl, coff + 24) as f64 / mvhd_ts as f64; }
                } else if ver == 1 && csz >= 40 {
                    mvhd_ts = read_u32_be(moov_pl, coff + 28);
                    if mvhd_ts > 0 { orig_dur_s = read_u64_be(moov_pl, coff + 32) as f64 / mvhd_ts as f64; }
                }
            }
            coff += csz;
        }
        if mvhd_ts == 0 { return Err("trim_mp4_no_mvhd".into()); }
        let st_c = start_s.max(0.0).min(orig_dur_s);
        let eff_dur_s = if dur_s > 0.0 { dur_s.min((orig_dur_s - st_c).max(0.0)) } else { (orig_dur_s - st_c).max(0.0) };
        let new_mvhd_dur = (eff_dur_s * mvhd_ts as f64).round() as u64;

        // Pass 2: rebuild moov children with updated mvhd/tkhd duration + edts/elst
        coff = 0;
        while coff + 8 <= moov_pl.len() {
            let csz = read_u32_be(moov_pl, coff) as usize;
            let cbt = &moov_pl[coff + 4..coff + 8];
            if csz < 8 || coff.saturating_add(csz) > moov_pl.len() { break; }
            let mut box_bytes = moov_pl[coff..coff + csz].to_vec();
            if cbt == b"mvhd" && csz >= 28 {
                let ver = box_bytes[8];
                if ver == 0 { write_u32_be(&mut box_bytes, 24, new_mvhd_dur as u32); }
                else if ver == 1 && csz >= 40 { write_u64_be(&mut box_bytes, 32, new_mvhd_dur); }
                new_moov_children.extend_from_slice(&box_bytes);
            } else if cbt == b"trak" {
                let md_ts = find_mdhd_timescale(&box_bytes[8..]).max(mvhd_ts);
                let mut tchildren = Vec::with_capacity(box_bytes.len() + 36);
                let mut toff = 8usize;
                while toff + 8 <= box_bytes.len() {
                    let tsz = read_u32_be(&box_bytes, toff) as usize;
                    let tbt = &box_bytes[toff + 4..toff + 8];
                    if tsz < 8 || toff.saturating_add(tsz) > box_bytes.len() { break; }
                    if tbt == b"edts" {
                        // Replace existing edts cleanly
                    } else if tbt == b"tkhd" && tsz >= 32 {
                        let mut tk = box_bytes[toff..toff + tsz].to_vec();
                        let ver = tk[8];
                        if ver == 0 { write_u32_be(&mut tk, 28, new_mvhd_dur as u32); }
                        else if ver == 1 && tsz >= 44 { write_u64_be(&mut tk, 36, new_mvhd_dur); }
                        tchildren.extend_from_slice(&tk);
                    } else {
                        tchildren.extend_from_slice(&box_bytes[toff..toff + tsz]);
                    }
                    toff += tsz;
                }
                let mtime = (st_c * md_ts as f64).round() as i32;
                tchildren.extend_from_slice(&build_edts_elst_v0(new_mvhd_dur as u32, mtime));
                let mut trak = Vec::with_capacity(8 + tchildren.len());
                trak.extend_from_slice(&((8 + tchildren.len()) as u32).to_be_bytes());
                trak.extend_from_slice(b"trak");
                trak.extend_from_slice(&tchildren);
                new_moov_children.extend_from_slice(&trak);
            } else {
                new_moov_children.extend_from_slice(&box_bytes);
            }
            coff += csz;
        }
        let new_moov_sz = 8 + new_moov_children.len();
        let delta = (new_moov_sz as i64) - (moov_sz as i64);
        if moov_pos < mdat_pos && delta != 0 {
            patch_mp4_chunk_offsets(&mut new_moov_children, delta);
        }
        let mut out = Vec::with_capacity((raw.len() as i64 + delta).max(0) as usize);
        out.extend_from_slice(&raw[..moov_pos]);
        out.extend_from_slice(&(new_moov_sz as u32).to_be_bytes());
        out.extend_from_slice(b"moov");
        out.extend_from_slice(&new_moov_children);
        out.extend_from_slice(&raw[moov_pos + moov_sz..]);
        fs::write(out_path, &out).map_err(|e| format!("trim_write:{e}"))?;
        let ms = t0.elapsed().as_millis();
        return Ok(format!(
            "{{\"ok\":true,\"zero_ffmpeg\":true,\"format\":\"mp4\",\"mode\":\"lossless_edts_elst\",\"in_bytes\":{in_bytes},\"out_bytes\":{},\"start_s\":{st_c:.3},\"duration_s\":{eff_dur_s:.3},\"elapsed_ms\":{ms}}}",
            out.len()
        ));
    }
    Err("trim_unsupported_container".into())
}
