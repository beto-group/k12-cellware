//! K12 Pure-Rust TF12-v10 (Qwen2.5-1.5B-Instruct HQ4+LoRA) Inference Engine (`std`-only, zero crates, zero Python).
//! Matches exact binary layout exported to `/opt/k12-pure/tf12_v10_{embed,l0..l27,lora}.bin` + `tokenizer.json`.
//! Designed to run in an auto-idle-evicting `--llm-worker` subprocess so `k12-pure.service` stays < 100 MB RSS.
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use crate::vm::{json_parse, GridVal};
const D_MODEL: usize = 1536;
const FFN_DIM: usize = 8960;
const N_LAYERS: usize = 28;
const N_HQ: usize = 12;
const N_HKV: usize = 2;
const HEAD_DIM: usize = 128;
const KV_DIM: usize = N_HKV * HEAD_DIM; // 256
const VOCAB_SIZE: usize = 151_936;
const LORA_R: usize = 8;
const LORA_SCALE: f32 = 2.0;
const RMS_EPS: f32 = 1e-6;
const ROPE_THETA: f32 = 1_000_000.0;
const MAX_SEQ: usize = 512;
const TOK_IM_START: u32 = 151_644;
const TOK_IM_END: u32 = 151_645;
const TOK_EOS: u32 = 151_643;
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) & 1) as u32;
    let exp = ((bits >> 10) & 0x1f) as i32;
    let frac = (bits & 0x03ff) as u32;
    if exp == 0 {
        if frac == 0 {
            f32::from_bits(sign << 31)
        } else {
            let mut e = -14i32;
            let mut f = frac;
            while (f & 0x0400) == 0 {
                f <<= 1;
                e -= 1;
            }
            f &= 0x03ff;
            let f_exp = ((e + 127) as u32) << 23;
            f32::from_bits((sign << 31) | f_exp | (f << 13))
        }
    } else if exp == 31 {
        let f_exp = 0xffu32 << 23;
        f32::from_bits((sign << 31) | f_exp | (frac << 13))
    } else {
        let f_exp = ((exp - 15 + 127) as u32) << 23;
        f32::from_bits((sign << 31) | f_exp | (frac << 13))
    }
}
fn read_f32_vec(r: &mut impl Read, n: usize) -> Result<Vec<f32>, String> {
    let mut raw = vec![0u8; n * 4];
    r.read_exact(&mut raw).map_err(|e| format!("read_f32:{e}"))?;
    let mut out = Vec::with_capacity(n);
    for ch in raw.chunks_exact(4) {
        out.push(f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]));
    }
    Ok(out)
}
fn read_f16_as_f32_vec(r: &mut impl Read, n: usize) -> Result<Vec<f32>, String> {
    let mut raw = vec![0u8; n * 2];
    r.read_exact(&mut raw).map_err(|e| format!("read_f16:{e}"))?;
    let mut out = Vec::with_capacity(n);
    for ch in raw.chunks_exact(2) {
        out.push(f16_to_f32(u16::from_le_bytes([ch[0], ch[1]])));
    }
    Ok(out)
}
// ---------- Persistent Zero-Spawn ThreadPool ----------
type TaskFn = fn(*const (), usize);
struct PoolInner {
    epoch: usize,
    shutdown: bool,
    task_fn: usize,
    task_ctx: usize,
    n_chunks: usize,
    next_chunk: AtomicUsize,
    done_count: AtomicUsize,
}
pub struct WorkPool {
    state: Arc<(Mutex<PoolInner>, Condvar, Condvar)>, // (lock, work_cv, done_cv)
    workers: Vec<std::thread::JoinHandle<()>>,
    n_threads: usize,
}
impl WorkPool {
    pub fn new(n_threads: usize) -> Self {
        let nt = n_threads.max(1);
        let state = Arc::new((
            Mutex::new(PoolInner {
                epoch: 0,
                shutdown: false,
                task_fn: 0,
                task_ctx: 0,
                n_chunks: 0,
                next_chunk: AtomicUsize::new(0),
                done_count: AtomicUsize::new(0),
            }),
            Condvar::new(),
            Condvar::new(),
        ));
        let mut workers = Vec::with_capacity(nt.saturating_sub(1));
        for _ in 1..nt {
            let st = Arc::clone(&state);
            let h = std::thread::spawn(move || {
                let mut seen_epoch = 0usize;
                loop {
                    let (t_fn, t_ctx, n_chunks, cur_epoch) = {
                        let (lk, work_cv, _) = &*st;
                        let mut g = match lk.lock() { Ok(g) => g, Err(_) => return };
                        while g.epoch == seen_epoch && !g.shutdown {
                            g = match work_cv.wait(g) { Ok(g) => g, Err(_) => return };
                        }
                        if g.shutdown { return; }
                        (g.task_fn, g.task_ctx, g.n_chunks, g.epoch)
                    };
                    seen_epoch = cur_epoch;
                    let func: TaskFn = unsafe { std::mem::transmute(t_fn) };
                    let ctx = t_ctx as *const ();
                    let mut did_any = false;
                    {
                        let (lk, _, done_cv) = &*st;
                        // Claim chunks until exhausted; synchronize completion safely via mutex+condvar.
                        loop {
                            let idx = {
                                let g = match lk.lock() { Ok(g) => g, Err(_) => return };
                                if g.epoch != cur_epoch { break; }
                                g.next_chunk.fetch_add(1, Ordering::Relaxed)
                            };
                            if idx >= n_chunks { break; }
                            did_any = true;
                            func(ctx, idx);
                        }
                        let _ = did_any;
                        let g = match lk.lock() { Ok(g) => g, Err(_) => return };
                        if g.epoch == cur_epoch {
                            let prev = g.done_count.fetch_add(1, Ordering::AcqRel);
                            if prev + 1 >= workers_needed_for(nt, n_chunks) {
                                done_cv.notify_one();
                            }
                        }
                    }
                }
            });
            workers.push(h);
        }
        Self { state, workers, n_threads: nt }
    }
    fn parallel_for<F: Fn(usize) + Sync>(&self, n_chunks: usize, f: &F) {
        if n_chunks <= 1 || self.n_threads <= 1 {
            for i in 0..n_chunks { f(i); }
            return;
        }
        fn trampoline<F: Fn(usize) + Sync>(ctx: *const (), idx: usize) {
            let rf = unsafe { &*(ctx as *const F) };
            rf(idx);
        }
        let fn_ptr = trampoline::<F> as TaskFn as usize;
        let ctx_ptr = (f as *const F) as usize;
        let (lk, work_cv, done_cv) = &*self.state;
        let cur_epoch = {
            let mut g = lk.lock().unwrap();
            g.task_fn = fn_ptr;
            g.task_ctx = ctx_ptr;
            g.n_chunks = n_chunks;
            g.next_chunk.store(1, Ordering::Relaxed); // caller takes chunk 0
            g.done_count.store(0, Ordering::Relaxed);
            g.epoch = g.epoch.wrapping_add(1);
            let ep = g.epoch;
            work_cv.notify_all();
            ep
        };
        // Caller runs chunk 0 and helps claim any remaining chunks.
        f(0);
        loop {
            let idx = {
                let g = lk.lock().unwrap();
                g.next_chunk.fetch_add(1, Ordering::Relaxed)
            };
            if idx >= n_chunks { break; }
            f(idx);
        }
        let mut g = lk.lock().unwrap();
        let target = workers_needed_for(self.n_threads, n_chunks);
        while g.epoch == cur_epoch && g.done_count.load(Ordering::Acquire) < target {
            g = done_cv.wait(g).unwrap();
        }
    }
}
#[inline]
fn workers_needed_for(n_threads: usize, _n_chunks: usize) -> usize {
    n_threads.saturating_sub(1)
}
impl Drop for WorkPool {
    fn drop(&mut self) {
        let (lk, work_cv, _) = &*self.state;
        if let Ok(mut g) = lk.lock() {
            g.shutdown = true;
            g.epoch = g.epoch.wrapping_add(1);
            work_cv.notify_all();
        }
        for h in self.workers.drain(..) {
            let _ = h.join();
        }
    }
}
// ---------- Quantized Activation Buffer & SIMD Dot Products ----------
pub struct QuantX {
    even: Vec<i8>,
    odd: Vec<i8>,
    full_63: Vec<i8>,
    scale_127: f32,
    scale_63: f32,
    sum_127: i32,
    sum_63: i32,
}
impl QuantX {
    pub fn new(max_dim: usize) -> Self {
        Self {
            even: vec![0i8; max_dim / 2 + 16],
            odd: vec![0i8; max_dim / 2 + 16],
            full_63: vec![0i8; max_dim + 16],
            scale_127: 0.0,
            scale_63: 0.0,
            sum_127: 0,
            sum_63: 0,
        }
    }
    pub fn pack_q4(&mut self, x: &[f32]) {
        let n = x.len();
        let mut m = 0.0f32;
        for &v in x {
            let a = v.abs();
            if a > m { m = a; }
        }
        if m == 0.0 {
            self.scale_127 = 0.0;
            self.sum_127 = 0;
            let half = n / 2;
            self.even[..half].fill(0);
            self.odd[..half].fill(0);
            return;
        }
        let sc = m / 127.0;
        let inv = 127.0 / m;
        self.scale_127 = sc;
        let half = n / 2;
        let mut sum = 0i32;
        for i in 0..half {
            let q0 = (x[i * 2] * inv).round().clamp(-127.0, 127.0) as i8;
            let q1 = (x[i * 2 + 1] * inv).round().clamp(-127.0, 127.0) as i8;
            self.even[i] = q0;
            self.odd[i] = q1;
            sum += (q0 as i32) + (q1 as i32);
        }
        self.sum_127 = sum;
    }
    pub fn pack_i8_63(&mut self, x: &[f32]) {
        let n = x.len();
        let mut m = 0.0f32;
        for &v in x {
            let a = v.abs();
            if a > m { m = a; }
        }
        if m == 0.0 {
            self.scale_63 = 0.0;
            self.sum_63 = 0;
            self.full_63[..n].fill(0);
            return;
        }
        let sc = m / 63.0;
        let inv = 63.0 / m;
        self.scale_63 = sc;
        let mut sum = 0i32;
        for i in 0..n {
            let q = (x[i] * inv).round().clamp(-63.0, 63.0) as i8;
            self.full_63[i] = q;
            sum += q as i32;
        }
        self.sum_63 = sum;
    }
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn q4_dot_i8_avx2(rb: &[u8], xe: &[i8], xo: &[i8], sum_xq: i32) -> i32 {
    use std::arch::x86_64::*;
    let len = rb.len();
    let mask0f = _mm256_set1_epi8(0x0f);
    let ones = _mm256_set1_epi16(1);
    let mut acc = _mm256_setzero_si256();
    let mut i = 0usize;
    while i + 128 <= len {
        let mut s16 = _mm256_setzero_si256();
        for k in 0..4 {
            let off = i + k * 32;
            let b = _mm256_loadu_si256(rb.as_ptr().add(off) as *const __m256i);
            let lo = _mm256_and_si256(b, mask0f);
            let hi = _mm256_and_si256(_mm256_srli_epi16(b, 4), mask0f);
            let ev = _mm256_loadu_si256(xe.as_ptr().add(off) as *const __m256i);
            let od = _mm256_loadu_si256(xo.as_ptr().add(off) as *const __m256i);
            let p0 = _mm256_maddubs_epi16(lo, ev);
            let p1 = _mm256_maddubs_epi16(hi, od);
            s16 = _mm256_add_epi16(s16, _mm256_add_epi16(p0, p1));
        }
        acc = _mm256_add_epi32(acc, _mm256_madd_epi16(s16, ones));
        i += 128;
    }
    while i + 32 <= len {
        let b = _mm256_loadu_si256(rb.as_ptr().add(i) as *const __m256i);
        let lo = _mm256_and_si256(b, mask0f);
        let hi = _mm256_and_si256(_mm256_srli_epi16(b, 4), mask0f);
        let ev = _mm256_loadu_si256(xe.as_ptr().add(i) as *const __m256i);
        let od = _mm256_loadu_si256(xo.as_ptr().add(i) as *const __m256i);
        let p0 = _mm256_maddubs_epi16(lo, ev);
        let p1 = _mm256_maddubs_epi16(hi, od);
        acc = _mm256_add_epi32(acc, _mm256_madd_epi16(_mm256_add_epi16(p0, p1), ones));
        i += 32;
    }
    let mut tmp = [0i32; 8];
    _mm256_storeu_si256(tmp.as_mut_ptr() as *mut __m256i, acc);
    let mut total: i32 = tmp.iter().sum();
    while i < len {
        let byte = rb[i];
        total += ((byte & 0x0f) as i32) * (xe[i] as i32) + ((byte >> 4) as i32) * (xo[i] as i32);
        i += 1;
    }
    total - 8 * sum_xq
}
#[inline]
fn q4_dot_i8_scalar(rb: &[u8], xe: &[i8], xo: &[i8], sum_xq: i32) -> i32 {
    let mut a0 = 0i32;
    let mut a1 = 0i32;
    let mut a2 = 0i32;
    let mut a3 = 0i32;
    let len = rb.len();
    let mut i = 0usize;
    while i + 4 <= len {
        let b0 = rb[i];
        let b1 = rb[i + 1];
        let b2 = rb[i + 2];
        let b3 = rb[i + 3];
        a0 += ((b0 & 0x0f) as i32) * (xe[i] as i32) + ((b0 >> 4) as i32) * (xo[i] as i32);
        a1 += ((b1 & 0x0f) as i32) * (xe[i + 1] as i32) + ((b1 >> 4) as i32) * (xo[i + 1] as i32);
        a2 += ((b2 & 0x0f) as i32) * (xe[i + 2] as i32) + ((b2 >> 4) as i32) * (xo[i + 2] as i32);
        a3 += ((b3 & 0x0f) as i32) * (xe[i + 3] as i32) + ((b3 >> 4) as i32) * (xo[i + 3] as i32);
        i += 4;
    }
    let mut total = a0 + a1 + a2 + a3;
    while i < len {
        let byte = rb[i];
        total += ((byte & 0x0f) as i32) * (xe[i] as i32) + ((byte >> 4) as i32) * (xo[i] as i32);
        i += 1;
    }
    total - 8 * sum_xq
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn i8_dot_i8_avx2(row: &[i8], xq: &[i8], sum_xq: i32) -> i32 {
    use std::arch::x86_64::*;
    let len = row.len();
    let sign80 = _mm256_set1_epi8(-128i8);
    let ones = _mm256_set1_epi16(1);
    let mut acc = _mm256_setzero_si256();
    let mut i = 0usize;
    while i + 32 <= len {
        let rv = _mm256_loadu_si256(row.as_ptr().add(i) as *const __m256i);
        let eu = _mm256_xor_si256(rv, sign80); // row + 128 in u8 [0..255]
        let xv = _mm256_loadu_si256(xq.as_ptr().add(i) as *const __m256i); // [-63..63]
        let p = _mm256_maddubs_epi16(eu, xv); // max 255*63*2 = 32130 <= 32767
        acc = _mm256_add_epi32(acc, _mm256_madd_epi16(p, ones));
        i += 32;
    }
    let mut tmp = [0i32; 8];
    _mm256_storeu_si256(tmp.as_mut_ptr() as *mut __m256i, acc);
    let mut total: i32 = tmp.iter().sum();
    while i < len {
        total += ((row[i] as u8).wrapping_add(128) as i32) * (xq[i] as i32);
        i += 1;
    }
    total - 128 * sum_xq
}
#[cfg(not(target_arch = "aarch64"))]
#[inline]
fn i8_dot_i8_scalar(row: &[i8], xq: &[i8], sum_xq: i32) -> i32 {
    let mut a0 = 0i32;
    let mut a1 = 0i32;
    let mut a2 = 0i32;
    let mut a3 = 0i32;
    let len = row.len();
    let mut i = 0usize;
    while i + 4 <= len {
        a0 += (row[i] as i32) * (xq[i] as i32);
        a1 += (row[i + 1] as i32) * (xq[i + 1] as i32);
        a2 += (row[i + 2] as i32) * (xq[i + 2] as i32);
        a3 += (row[i + 3] as i32) * (xq[i + 3] as i32);
        i += 4;
    }
    let mut total = a0 + a1 + a2 + a3;
    while i < len {
        total += (row[i] as i32) * (xq[i] as i32);
        i += 1;
    }
    let _ = sum_xq;
    total
}
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "dotprod")]
#[inline]
unsafe fn sdot_4s(
    mut acc: std::arch::aarch64::int32x4_t,
    a: std::arch::aarch64::int8x16_t,
    b: std::arch::aarch64::int8x16_t,
) -> std::arch::aarch64::int32x4_t {
    core::arch::asm!(
        "sdot {acc:v}.4s, {a:v}.16b, {b:v}.16b",
        acc = inout(vreg) acc,
        a = in(vreg) a,
        b = in(vreg) b,
        options(pure, nomem, nostack),
    );
    acc
}
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "dotprod")]
unsafe fn q4_dot_i8_neon_dotprod(rb: &[u8], xe: &[i8], xo: &[i8], sum_xq: i32) -> i32 {
    use std::arch::aarch64::*;
    let len = rb.len();
    let mask0f = vdupq_n_u8(0x0f);
    let mut acc = vdupq_n_s32(0);
    let mut i = 0usize;
    while i + 16 <= len {
        let b = vld1q_u8(rb.as_ptr().add(i));
        let lo = vreinterpretq_s8_u8(vandq_u8(b, mask0f));
        let hi = vreinterpretq_s8_u8(vshrq_n_u8::<4>(b));
        let ev = vld1q_s8(xe.as_ptr().add(i));
        let od = vld1q_s8(xo.as_ptr().add(i));
        acc = sdot_4s(acc, lo, ev);
        acc = sdot_4s(acc, hi, od);
        i += 16;
    }
    let mut total: i32 = vaddvq_s32(acc);
    while i < len {
        let byte = rb[i];
        total += ((byte & 0x0f) as i32) * (xe[i] as i32) + ((byte >> 4) as i32) * (xo[i] as i32);
        i += 1;
    }
    total - 8 * sum_xq
}
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn q4_dot_i8_neon(rb: &[u8], xe: &[i8], xo: &[i8], sum_xq: i32) -> i32 {
    use std::arch::aarch64::*;
    let len = rb.len();
    let mask0f = vdupq_n_u8(0x0f);
    let mut acc = vdupq_n_s32(0);
    let mut i = 0usize;
    while i + 16 <= len {
        let b = vld1q_u8(rb.as_ptr().add(i));
        let lo = vreinterpretq_s8_u8(vandq_u8(b, mask0f));
        let hi = vreinterpretq_s8_u8(vshrq_n_u8::<4>(b));
        let ev = vld1q_s8(xe.as_ptr().add(i));
        let od = vld1q_s8(xo.as_ptr().add(i));
        acc = vpadalq_s16(acc, vmull_s8(vget_low_s8(lo), vget_low_s8(ev)));
        acc = vpadalq_s16(acc, vmull_s8(vget_high_s8(lo), vget_high_s8(ev)));
        acc = vpadalq_s16(acc, vmull_s8(vget_low_s8(hi), vget_low_s8(od)));
        acc = vpadalq_s16(acc, vmull_s8(vget_high_s8(hi), vget_high_s8(od)));
        i += 16;
    }
    let mut total: i32 = vaddvq_s32(acc);
    while i < len {
        let byte = rb[i];
        total += ((byte & 0x0f) as i32) * (xe[i] as i32) + ((byte >> 4) as i32) * (xo[i] as i32);
        i += 1;
    }
    total - 8 * sum_xq
}
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "dotprod")]
unsafe fn i8_dot_i8_neon_dotprod(row: &[i8], xq: &[i8]) -> i32 {
    use std::arch::aarch64::*;
    let len = row.len();
    let mut acc = vdupq_n_s32(0);
    let mut i = 0usize;
    while i + 16 <= len {
        let rv = vld1q_s8(row.as_ptr().add(i));
        let xv = vld1q_s8(xq.as_ptr().add(i));
        acc = sdot_4s(acc, rv, xv);
        i += 16;
    }
    let mut total: i32 = vaddvq_s32(acc);
    while i < len {
        total += (row[i] as i32) * (xq[i] as i32);
        i += 1;
    }
    total
}
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn i8_dot_i8_neon(row: &[i8], xq: &[i8]) -> i32 {
    use std::arch::aarch64::*;
    let len = row.len();
    let mut acc = vdupq_n_s32(0);
    let mut i = 0usize;
    while i + 16 <= len {
        let rv = vld1q_s8(row.as_ptr().add(i));
        let xv = vld1q_s8(xq.as_ptr().add(i));
        acc = vpadalq_s16(acc, vmull_s8(vget_low_s8(rv), vget_low_s8(xv)));
        acc = vpadalq_s16(acc, vmull_s8(vget_high_s8(rv), vget_high_s8(xv)));
        i += 16;
    }
    let mut total: i32 = vaddvq_s32(acc);
    while i < len {
        total += (row[i] as i32) * (xq[i] as i32);
        i += 1;
    }
    total
}
#[inline]
fn simd_backend_name(use_fast_simd: bool) -> &'static str {
    #[cfg(target_arch = "x86_64")]
    { if use_fast_simd { "avx2-maddubs" } else { "scalar-i8" } }
    #[cfg(target_arch = "aarch64")]
    { if use_fast_simd { "neon-dotprod" } else { "neon-vmull" } }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    { let _ = use_fast_simd; "scalar-i8" }
}
pub fn q4_lora_matvec_fast(
    q4: &[u8],
    sc: &[f32],
    bias: Option<&[f32]>,
    lora_a: &[f32],
    lora_b: &[f32],
    x: &[f32],
    qx: &QuantX,
    out: &mut [f32],
    in_dim: usize,
    pool: Option<&WorkPool>,
    use_avx2: bool,
) {
    let out_dim = out.len();
    let row_bytes = in_dim / 2;
    let mut ax = [0.0f32; LORA_R];
    for k in 0..LORA_R {
        let arow = &lora_a[k * in_dim..(k + 1) * in_dim];
        let mut s = 0.0f32;
        for j in 0..in_dim {
            s += arow[j] * x[j];
        }
        ax[k] = s * LORA_SCALE;
    }
    let xe = &qx.even[..row_bytes];
    let xo = &qx.odd[..row_bytes];
    let x_sc = qx.scale_127;
    let sum_xq = qx.sum_127;
    let calc_row = |r: usize| -> f32 {
        let dot_i32 = if x_sc == 0.0 {
            0
        } else {
            let rb = &q4[r * row_bytes..(r + 1) * row_bytes];
            #[cfg(target_arch = "x86_64")]
            {
                if use_avx2 {
                    unsafe { q4_dot_i8_avx2(rb, xe, xo, sum_xq) }
                } else {
                    q4_dot_i8_scalar(rb, xe, xo, sum_xq)
                }
            }
            #[cfg(target_arch = "aarch64")]
            {
                if use_avx2 {
                    unsafe { q4_dot_i8_neon_dotprod(rb, xe, xo, sum_xq) }
                } else {
                    unsafe { q4_dot_i8_neon(rb, xe, xo, sum_xq) }
                }
            }
            #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
            {
                let _ = use_avx2;
                q4_dot_i8_scalar(rb, xe, xo, sum_xq)
            }
        };
        let mut y = (dot_i32 as f32) * x_sc * sc[r];
        if let Some(b) = bias { y += b[r]; }
        let brow = &lora_b[r * LORA_R..(r + 1) * LORA_R];
        for k in 0..LORA_R { y += brow[k] * ax[k]; }
        y
    };
    if out_dim < 512 || pool.is_none() || pool.map(|p| p.n_threads).unwrap_or(1) <= 1 {
        for r in 0..out_dim { out[r] = calc_row(r); }
        return;
    }
    let pl = pool.unwrap();
    let n_chunks = pl.n_threads * 2;
    let chunk = (out_dim + n_chunks - 1) / n_chunks;
    let out_ptr = out.as_mut_ptr() as usize;
    pl.parallel_for(n_chunks, &|ci: usize| {
        let st = ci * chunk;
        let en = (st + chunk).min(out_dim);
        if st >= en { return; }
        let ptr = out_ptr as *mut f32;
        for r in st..en {
            let v = calc_row(r);
            unsafe { *ptr.add(r) = v; }
        }
    });
}
pub fn q4_lora_matmul_batch(
    q4: &[u8],
    sc: &[f32],
    bias: Option<&[f32]>,
    lora_a: &[f32],
    lora_b: &[f32],
    xs: &[f32],       // [batch, in_dim]
    qxs: &[QuantX],   // [batch]
    outs: &mut [f32], // [batch, out_dim]
    batch: usize,
    in_dim: usize,
    out_dim: usize,
    pool: Option<&WorkPool>,
    use_avx2: bool,
) {
    if batch == 0 { return; }
    let row_bytes = in_dim / 2;
    let mut ax_all = vec![[0.0f32; LORA_R]; batch];
    for b in 0..batch {
        let xb = &xs[b * in_dim..(b + 1) * in_dim];
        for k in 0..LORA_R {
            let arow = &lora_a[k * in_dim..(k + 1) * in_dim];
            let mut s = 0.0f32;
            for j in 0..in_dim {
                s += arow[j] * xb[j];
            }
            ax_all[b][k] = s * LORA_SCALE;
        }
    }
    #[cfg(target_os = "macos")]
    if batch >= 4 && !crate::sandbox::is_sandboxed() {
        let mut wf = vec![0.0f32; out_dim * in_dim];
        for r in 0..out_dim {
            let (sr, rb, dst) = (sc[r], &q4[r * row_bytes..(r + 1) * row_bytes], &mut wf[r * in_dim..(r + 1) * in_dim]);
            for (ci, &byte) in rb.iter().enumerate() {
                dst[ci * 2] = ((byte & 0x0f) as i32 - 8) as f32 * sr;
                dst[ci * 2 + 1] = ((byte >> 4) as i32 - 8) as f32 * sr;
            }
        }
        if crate::vt_abi::amx_sgemm_rowmajor(batch, out_dim, in_dim, xs, &wf, outs) {
            for b in 0..batch {
                let (ax, row) = (&ax_all[b], &mut outs[b * out_dim..(b + 1) * out_dim]);
                for r in 0..out_dim {
                    let mut y = row[r] + bias.map(|v| v[r]).unwrap_or(0.0);
                    let brow = &lora_b[r * LORA_R..(r + 1) * LORA_R];
                    for k in 0..LORA_R { y += brow[k] * ax[k]; }
                    row[r] = y;
                }
            }
            return;
        }
    }
    let ax_ptr = ax_all.as_ptr() as usize;
    let qxs_ptr = qxs.as_ptr() as usize;
    let outs_ptr = outs.as_mut_ptr() as usize;
    let calc_row_batch = |r: usize| {
        let rb = &q4[r * row_bytes..(r + 1) * row_bytes];
        let sc_r = sc[r];
        let b_r = bias.map(|v| v[r]).unwrap_or(0.0);
        let brow = &lora_b[r * LORA_R..(r + 1) * LORA_R];
        let ax_slice = unsafe { std::slice::from_raw_parts(ax_ptr as *const [f32; LORA_R], batch) };
        let qx_slice = unsafe { std::slice::from_raw_parts(qxs_ptr as *const QuantX, batch) };
        let out_p = outs_ptr as *mut f32;
        for b in 0..batch {
            let qx = &qx_slice[b];
            let x_sc = qx.scale_127;
            let dot_i32 = if x_sc == 0.0 {
                0
            } else {
                let xe = &qx.even[..row_bytes];
                let xo = &qx.odd[..row_bytes];
                let sum_xq = qx.sum_127;
                #[cfg(target_arch = "x86_64")]
                {
                    if use_avx2 {
                        unsafe { q4_dot_i8_avx2(rb, xe, xo, sum_xq) }
                    } else {
                        q4_dot_i8_scalar(rb, xe, xo, sum_xq)
                    }
                }
                #[cfg(target_arch = "aarch64")]
                {
                    if use_avx2 {
                        unsafe { q4_dot_i8_neon_dotprod(rb, xe, xo, sum_xq) }
                    } else {
                        unsafe { q4_dot_i8_neon(rb, xe, xo, sum_xq) }
                    }
                }
                #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
                {
                    let _ = use_avx2;
                    q4_dot_i8_scalar(rb, xe, xo, sum_xq)
                }
            };
            let mut y = (dot_i32 as f32) * x_sc * sc_r + b_r;
            let ax = &ax_slice[b];
            for k in 0..LORA_R { y += brow[k] * ax[k]; }
            unsafe { *out_p.add(b * out_dim + r) = y; }
        }
    };
    if out_dim < 512 || pool.is_none() || pool.map(|p| p.n_threads).unwrap_or(1) <= 1 {
        for r in 0..out_dim { calc_row_batch(r); }
        return;
    }
    let pl = pool.unwrap();
    let n_chunks = pl.n_threads * 2;
    let chunk = (out_dim + n_chunks - 1) / n_chunks;
    pl.parallel_for(n_chunks, &|ci: usize| {
        let st = ci * chunk;
        let en = (st + chunk).min(out_dim);
        for r in st..en { calc_row_batch(r); }
    });
}
struct LinearQ4 {
    in_dim: usize,
    #[allow(dead_code)]
    out_dim: usize,
    q4: Vec<u8>,
    sc: Vec<f32>,
    bias: Option<Vec<f32>>,
    lora_a: Vec<f32>,
    lora_b: Vec<f32>,
}
impl LinearQ4 {
    fn load(fl: &mut impl Read, flo: &mut impl Read, in_dim: usize, out_dim: usize, has_bias: bool) -> Result<Self, String> {
        let mut q4 = vec![0u8; out_dim * (in_dim / 2)];
        fl.read_exact(&mut q4).map_err(|e| format!("read_q4:{e}"))?;
        let sc = read_f32_vec(fl, out_dim)?;
        let bias = if has_bias { Some(read_f32_vec(fl, out_dim)?) } else { None };
        let lora_a = read_f16_as_f32_vec(flo, LORA_R * in_dim)?;
        let lora_b = read_f16_as_f32_vec(flo, out_dim * LORA_R)?;
        Ok(Self { in_dim, out_dim, q4, sc, bias, lora_a, lora_b })
    }
    fn forward_fast(&self, x: &[f32], qx: &QuantX, out: &mut [f32], pool: &WorkPool, use_avx2: bool) {
        q4_lora_matvec_fast(
            &self.q4, &self.sc, self.bias.as_deref(), &self.lora_a, &self.lora_b,
            x, qx, out, self.in_dim, Some(pool), use_avx2,
        );
    }
    fn forward_batch(&self, xs: &[f32], qxs: &[QuantX], outs: &mut [f32], batch: usize, pool: &WorkPool, use_avx2: bool) {
        q4_lora_matmul_batch(
            &self.q4, &self.sc, self.bias.as_deref(), &self.lora_a, &self.lora_b,
            xs, qxs, outs, batch, self.in_dim, self.out_dim, Some(pool), use_avx2,
        );
    }
}
struct Layer {
    in_norm: Vec<f32>,
    post_norm: Vec<f32>,
    wq: LinearQ4,
    wk: LinearQ4,
    wv: LinearQ4,
    wo: LinearQ4,
    wg: LinearQ4,
    wu: LinearQ4,
    wd: LinearQ4,
}
// ---------- Pure-Rust GPT-2/Qwen2.5 Byte-Level BPE Tokenizer ----------
fn build_byte_to_unicode() -> ([char; 256], HashMap<char, u8>) {
    let mut b2u = ['\0'; 256];
    let mut used = [false; 256];
    for b in b'!'..=b'~' { used[b as usize] = true; b2u[b as usize] = b as char; }
    for b in 0xa1u8..=0xacu8 { used[b as usize] = true; b2u[b as usize] = b as char; }
    for b in 0xaeu8..=0xffu8 { used[b as usize] = true; b2u[b as usize] = b as char; }
    let mut extra = 0u32;
    for b in 0usize..256 {
        if !used[b] {
            b2u[b] = char::from_u32(256 + extra).unwrap_or('?');
            extra += 1;
        }
    }
    let mut u2b = HashMap::with_capacity(256);
    for (b, &ch) in b2u.iter().enumerate() {
        u2b.insert(ch, b as u8);
    }
    (b2u, u2b)
}
fn parse_json_str_at(bytes: &[u8], i: &mut usize) -> Option<String> {
    if *i >= bytes.len() || bytes[*i] != b'"' { return None; }
    *i += 1;
    let mut out = Vec::new();
    while *i < bytes.len() {
        let b = bytes[*i];
        *i += 1;
        if b == b'"' {
            return String::from_utf8(out).ok();
        }
        if b == b'\\' && *i < bytes.len() {
            let e = bytes[*i];
            *i += 1;
            match e {
                b'"' => out.push(b'"'),
                b'\\' => out.push(b'\\'),
                b'/' => out.push(b'/'),
                b'b' => out.push(8),
                b'f' => out.push(12),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'u' if *i + 4 <= bytes.len() => {
                    let hx = std::str::from_utf8(&bytes[*i..*i + 4]).ok()?;
                    let mut cp = u32::from_str_radix(hx, 16).ok()?;
                    *i += 4;
                    if (0xD800..=0xDBFF).contains(&cp) && *i + 6 <= bytes.len() && &bytes[*i..*i + 2] == b"\\u" {
                        if let Ok(lhx) = std::str::from_utf8(&bytes[*i + 2..*i + 6]) {
                            if let Ok(lo) = u32::from_str_radix(lhx, 16) {
                                if (0xDC00..=0xDFFF).contains(&lo) {
                                    cp = 0x10000 + (((cp - 0xD800) << 10) | (lo - 0xDC00));
                                    *i += 6;
                                }
                            }
                        }
                    }
                    if let Some(ch) = char::from_u32(cp) {
                        let mut tmp = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                    }
                }
                o => out.push(o),
            }
        } else {
            out.push(b);
        }
    }
    None
}
fn skip_ws(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && matches!(bytes[*i], b' ' | b'\n' | b'\r' | b'\t') {
        *i += 1;
    }
}
fn find_key_value_start(src: &[u8], key: &str, start_from: usize) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let nb = needle.as_bytes();
    let mut pos = start_from;
    while pos + nb.len() < src.len() {
        if let Some(rel) = src[pos..].windows(nb.len()).position(|w| w == nb) {
            let mut j = pos + rel + nb.len();
            skip_ws(src, &mut j);
            if j < src.len() && src[j] == b':' {
                j += 1;
                skip_ws(src, &mut j);
                return Some(j);
            }
            pos += rel + 1;
        } else {
            break;
        }
    }
    None
}
pub struct BpeTokenizer {
    vocab: HashMap<String, u32>,
    id_to_tok: Vec<String>,
    merges: HashMap<(String, String), usize>,
    b2u: [char; 256],
    u2b: HashMap<char, u8>,
    specials: Vec<(String, u32)>,
}
impl BpeTokenizer {
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = fs::read(path).map_err(|e| format!("read_tok:{e}"))?;
        let (b2u, u2b) = build_byte_to_unicode();
        let mut vocab = HashMap::<String, u32>::with_capacity(VOCAB_SIZE);
        let mut max_id = 0usize;
        // Parse "model" -> "vocab" object
        let model_pos = find_key_value_start(&raw, "model", 0).ok_or("tok_no_model")?;
        let vocab_pos = find_key_value_start(&raw, "vocab", model_pos).ok_or("tok_no_vocab")?;
        let mut i = vocab_pos;
        if i >= raw.len() || raw[i] != b'{' { return Err("tok_bad_vocab".into()); }
        i += 1;
        loop {
            skip_ws(&raw, &mut i);
            if i >= raw.len() || raw[i] == b'}' { break; }
            if raw[i] == b',' { i += 1; continue; }
            let k = parse_json_str_at(&raw, &mut i).ok_or("tok_bad_vkey")?;
            skip_ws(&raw, &mut i);
            if i < raw.len() && raw[i] == b':' { i += 1; }
            skip_ws(&raw, &mut i);
            let ns = i;
            while i < raw.len() && raw[i].is_ascii_digit() { i += 1; }
            let id: u32 = std::str::from_utf8(&raw[ns..i]).unwrap_or("0").parse().unwrap_or(0);
            if id as usize > max_id { max_id = id as usize; }
            vocab.insert(k, id);
        }
        // Parse "added_tokens" array
        let mut specials = Vec::new();
        if let Some(at_pos) = find_key_value_start(&raw, "added_tokens", 0) {
            if at_pos < raw.len() && raw[at_pos] == b'[' {
                let mut j = at_pos + 1;
                while j < raw.len() {
                    skip_ws(&raw, &mut j);
                    if j >= raw.len() || raw[j] == b']' { break; }
                    if raw[j] == b',' { j += 1; continue; }
                    if raw[j] == b'{' {
                        let start_obj = j;
                        let mut depth = 0i32;
                        let mut in_s = false;
                        while j < raw.len() {
                            let c = raw[j];
                            if in_s {
                                if c == b'\\' { j += 2; continue; }
                                if c == b'"' { in_s = false; }
                            } else if c == b'"' {
                                in_s = true;
                            } else if c == b'{' {
                                depth += 1;
                            } else if c == b'}' {
                                depth -= 1;
                                if depth == 0 { j += 1; break; }
                            }
                            j += 1;
                        }
                        let obj = &raw[start_obj..j];
                        let id_opt = find_key_value_start(obj, "id", 0).and_then(|mut p| {
                            let s0 = p;
                            while p < obj.len() && obj[p].is_ascii_digit() { p += 1; }
                            std::str::from_utf8(&obj[s0..p]).ok()?.parse::<u32>().ok()
                        });
                        let ct_opt = find_key_value_start(obj, "content", 0).and_then(|mut p| parse_json_str_at(obj, &mut p));
                        if let (Some(id), Some(ct)) = (id_opt, ct_opt) {
                            if id as usize > max_id { max_id = id as usize; }
                            vocab.insert(ct.clone(), id);
                            if !ct.is_empty() { specials.push((ct, id)); }
                        }
                    } else {
                        j += 1;
                    }
                }
            }
        }
        specials.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        // Parse "merges" array (supports both "a b" strings and ["a", "b"] pairs)
        let mut merges = HashMap::<(String, String), usize>::with_capacity(160_000);
        if let Some(m_pos) = find_key_value_start(&raw, "merges", model_pos) {
            if m_pos < raw.len() && raw[m_pos] == b'[' {
                let mut k = m_pos + 1;
                let mut rank = 0usize;
                while k < raw.len() {
                    skip_ws(&raw, &mut k);
                    if k >= raw.len() || raw[k] == b']' { break; }
                    if raw[k] == b',' { k += 1; continue; }
                    if raw[k] == b'"' {
                        if let Some(s) = parse_json_str_at(&raw, &mut k) {
                            if let Some((a, b)) = s.split_once(' ') {
                                merges.insert((a.to_string(), b.to_string()), rank);
                                rank += 1;
                            }
                        }
                    } else if raw[k] == b'[' {
                        k += 1;
                        skip_ws(&raw, &mut k);
                        let a = parse_json_str_at(&raw, &mut k);
                        skip_ws(&raw, &mut k);
                        if k < raw.len() && raw[k] == b',' { k += 1; }
                        skip_ws(&raw, &mut k);
                        let b = parse_json_str_at(&raw, &mut k);
                        while k < raw.len() && raw[k] != b']' { k += 1; }
                        if k < raw.len() { k += 1; }
                        if let (Some(sa), Some(sb)) = (a, b) {
                            merges.insert((sa, sb), rank);
                            rank += 1;
                        }
                    } else {
                        break;
                    }
                }
            }
        }
        let mut id_to_tok = vec![String::new(); max_id + 1];
        for (tok, &id) in &vocab {
            if (id as usize) < id_to_tok.len() {
                id_to_tok[id as usize] = tok.clone();
            }
        }
        Ok(Self { vocab, id_to_tok, merges, b2u, u2b, specials })
    }
    fn encode_chunk(&self, chunk: &str, out: &mut Vec<u32>) {
        if chunk.is_empty() { return; }
        let mut syms: Vec<String> = chunk.bytes().map(|b| self.b2u[b as usize].to_string()).collect();
        while syms.len() > 1 {
            let mut best_rank = usize::MAX;
            let mut best_idx = usize::MAX;
            for i in 0..syms.len() - 1 {
                if let Some(&r) = self.merges.get(&(syms[i].clone(), syms[i + 1].clone())) {
                    if r < best_rank {
                        best_rank = r;
                        best_idx = i;
                    }
                }
            }
            if best_idx == usize::MAX { break; }
            let merged = format!("{}{}", syms[best_idx], syms[best_idx + 1]);
            syms[best_idx] = merged;
            syms.remove(best_idx + 1);
        }
        for s in syms {
            if let Some(&id) = self.vocab.get(&s) {
                out.push(id);
            }
        }
    }
    pub fn encode(&self, text: &str) -> Vec<u32> {
        let mut out = Vec::new();
        let mut pos = 0usize;
        while pos < text.len() {
            let tail = &text[pos..];
            let mut matched = false;
            for (sp, id) in &self.specials {
                if tail.starts_with(sp.as_str()) {
                    out.push(*id);
                    pos += sp.len();
                    matched = true;
                    break;
                }
            }
            if matched { continue; }
            // Advance to next special token or end, split into coarse word/ws chunks for fast BPE
            let mut end = text.len();
            for (sp, _) in &self.specials {
                if let Some(rel) = tail.find(sp.as_str()) {
                    if pos + rel < end { end = pos + rel; }
                }
            }
            let seg = &text[pos..end];
            let mut c0 = 0usize;
            let bytes = seg.as_bytes();
            while c0 < bytes.len() {
                let mut c1 = c0 + 1;
                if bytes[c0] == b'\n' || bytes[c0] == b'\r' {
                    while c1 < bytes.len() && (bytes[c1] == b'\n' || bytes[c1] == b'\r') { c1 += 1; }
                } else {
                    if bytes[c0] == b' ' { c1 = c0 + 1; }
                    let first_is_alnum = c0 < bytes.len() && (bytes[c0].is_ascii_alphanumeric() || bytes[c0] >= 0x80);
                    let next_is_alnum = c1 < bytes.len() && (bytes[c1].is_ascii_alphanumeric() || bytes[c1] >= 0x80);
                    if first_is_alnum || (bytes[c0] == b' ' && next_is_alnum) {
                        while c1 < bytes.len() && (bytes[c1].is_ascii_alphanumeric() || bytes[c1] >= 0x80) { c1 += 1; }
                    } else if bytes[c0] != b' ' {
                        while c1 < bytes.len() && !bytes[c1].is_ascii_alphanumeric() && bytes[c1] != b' ' && bytes[c1] != b'\n' && bytes[c1] != b'\r' && bytes[c1] < 0x80 {
                            c1 += 1;
                        }
                    }
                }
                while c1 < bytes.len() && !seg.is_char_boundary(c1) { c1 += 1; }
                self.encode_chunk(&seg[c0..c1], &mut out);
                c0 = c1;
            }
            pos = end;
        }
        out
    }
    pub fn decode_tokens(&self, ids: &[u32]) -> String {
        let mut raw = Vec::new();
        for &id in ids {
            if id == TOK_IM_END || id == TOK_IM_START || id == TOK_EOS {
                continue;
            }
            if let Some(tok) = self.id_to_tok.get(id as usize) {
                for ch in tok.chars() {
                    if let Some(&b) = self.u2b.get(&ch) {
                        raw.push(b);
                    } else {
                        let mut tmp = [0u8; 4];
                        raw.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                    }
                }
            }
        }
        String::from_utf8_lossy(&raw).to_string()
    }
}
struct ScratchBuf {
    x: Vec<f32>,
    xn: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    attn: Vec<f32>,
    o: Vec<f32>,
    gate: Vec<f32>,
    up: Vec<f32>,
    scores: Vec<f32>,
    qx: QuantX,
}
impl ScratchBuf {
    fn new() -> Self {
        Self {
            x: vec![0.0f32; D_MODEL],
            xn: vec![0.0f32; D_MODEL],
            q: vec![0.0f32; D_MODEL],
            k: vec![0.0f32; KV_DIM],
            v: vec![0.0f32; KV_DIM],
            attn: vec![0.0f32; D_MODEL],
            o: vec![0.0f32; D_MODEL],
            gate: vec![0.0f32; FFN_DIM],
            up: vec![0.0f32; FFN_DIM],
            scores: vec![0.0f32; MAX_SEQ],
            qx: QuantX::new(FFN_DIM),
        }
    }
}
pub struct Tf12V10 {
    emb_i8: Vec<i8>,
    emb_sc: Vec<f32>,
    final_norm: Vec<f32>,
    layers: Vec<Layer>,
    tok: BpeTokenizer,
    pool: WorkPool,
    use_avx2: bool,
    rope_cos: Vec<f32>,
    rope_sin: Vec<f32>,
}
impl Tf12V10 {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let emb_path = dir.join("tf12_v10_embed.bin");
        let lora_path = dir.join("tf12_v10_lora.bin");
        let tok_path = dir.join("tokenizer.json");
        let mut fe = fs::File::open(&emb_path).map_err(|e| format!("open_emb:{e}"))?;
        let mut eb = vec![0u8; VOCAB_SIZE * D_MODEL];
        fe.read_exact(&mut eb).map_err(|e| format!("read_emb_i8:{e}"))?;
        let emb_i8: Vec<i8> = eb.into_iter().map(|b| b as i8).collect();
        let emb_sc = read_f32_vec(&mut fe, VOCAB_SIZE)?;
        let final_norm = read_f32_vec(&mut fe, D_MODEL)?;
        let mut flo = fs::File::open(&lora_path).map_err(|e| format!("open_lora:{e}"))?;
        let mut layers = Vec::with_capacity(N_LAYERS);
        for li in 0..N_LAYERS {
            let lp = dir.join(format!("tf12_v10_l{li}.bin"));
            let mut fl = fs::File::open(&lp).map_err(|e| format!("open_l{li}:{e}"))?;
            let in_norm = read_f32_vec(&mut fl, D_MODEL)?;
            let post_norm = read_f32_vec(&mut fl, D_MODEL)?;
            let wq = LinearQ4::load(&mut fl, &mut flo, D_MODEL, D_MODEL, true)?;
            let wk = LinearQ4::load(&mut fl, &mut flo, D_MODEL, KV_DIM, true)?;
            let wv = LinearQ4::load(&mut fl, &mut flo, D_MODEL, KV_DIM, true)?;
            let wo = LinearQ4::load(&mut fl, &mut flo, D_MODEL, D_MODEL, false)?;
            let wg = LinearQ4::load(&mut fl, &mut flo, D_MODEL, FFN_DIM, false)?;
            let wu = LinearQ4::load(&mut fl, &mut flo, D_MODEL, FFN_DIM, false)?;
            let wd = LinearQ4::load(&mut fl, &mut flo, FFN_DIM, D_MODEL, false)?;
            layers.push(Layer { in_norm, post_norm, wq, wk, wv, wo, wg, wu, wd });
        }
        let tok = BpeTokenizer::load(&tok_path)?;
        let n_threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
        let pool = WorkPool::new(n_threads);
        #[cfg(target_arch = "x86_64")]
        let use_avx2 = std::is_x86_feature_detected!("avx2");
        #[cfg(target_arch = "aarch64")]
        let use_avx2 = std::arch::is_aarch64_feature_detected!("dotprod");
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let use_avx2 = false;
        let half = HEAD_DIM / 2;
        let mut rope_cos = vec![0.0f32; MAX_SEQ * half];
        let mut rope_sin = vec![0.0f32; MAX_SEQ * half];
        for pos in 0..MAX_SEQ {
            for i in 0..half {
                let freq = 1.0f32 / ROPE_THETA.powf((2 * i) as f32 / (HEAD_DIM as f32));
                let ang = (pos as f32) * freq;
                rope_cos[pos * half + i] = ang.cos();
                rope_sin[pos * half + i] = ang.sin();
            }
        }
        Ok(Self { emb_i8, emb_sc, final_norm, layers, tok, pool, use_avx2, rope_cos, rope_sin })
    }
    pub fn simd_name(&self) -> &'static str {
        simd_backend_name(self.use_avx2)
    }
    fn rms_norm(x: &[f32], w: &[f32], out: &mut [f32]) {
        let mut ss = 0.0f32;
        for &v in x { ss += v * v; }
        let inv = 1.0 / (ss / (x.len() as f32) + RMS_EPS).sqrt();
        for i in 0..x.len() { out[i] = x[i] * inv * w[i]; }
    }
    fn apply_rope(&self, vec: &mut [f32], n_heads: usize, pos: usize) {
        let half = HEAD_DIM / 2;
        let cb = &self.rope_cos[pos * half..(pos + 1) * half];
        let sb = &self.rope_sin[pos * half..(pos + 1) * half];
        for h in 0..n_heads {
            let hd = &mut vec[h * HEAD_DIM..(h + 1) * HEAD_DIM];
            for i in 0..half {
                let x0 = hd[i];
                let x1 = hd[i + half];
                hd[i] = x0 * cb[i] - x1 * sb[i];
                hd[i + half] = x0 * sb[i] + x1 * cb[i];
            }
        }
    }
    fn lm_head_argmax(&self, x_norm: &[f32], qx: &mut QuantX) -> u32 {
        qx.pack_i8_63(x_norm);
        let xq = &qx.full_63[..D_MODEL];
        let x_sc = qx.scale_63;
        let sum_xq = qx.sum_63;
        let use_avx2 = self.use_avx2;
        #[cfg(not(target_arch = "x86_64"))]
        let _ = (use_avx2, sum_xq);
        let emb_i8 = &self.emb_i8;
        let emb_sc = &self.emb_sc;
        let score_range = |start: usize, end: usize| -> (u32, f32) {
            let mut best_id = start as u32;
            let mut best_sc = f32::NEG_INFINITY;
            for v in start..end {
                let row = &emb_i8[v * D_MODEL..(v + 1) * D_MODEL];
                let dot_i32 = {
                    #[cfg(target_arch = "x86_64")]
                    {
                        if use_avx2 { unsafe { i8_dot_i8_avx2(row, xq, sum_xq) } }
                        else { i8_dot_i8_scalar(row, xq, sum_xq) }
                    }
                    #[cfg(target_arch = "aarch64")]
                    {
                        if use_avx2 { unsafe { i8_dot_i8_neon_dotprod(row, xq) } }
                        else { unsafe { i8_dot_i8_neon(row, xq) } }
                    }
                    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
                    {
                        i8_dot_i8_scalar(row, xq, sum_xq)
                    }
                };
                let sc = (dot_i32 as f32) * x_sc * emb_sc[v];
                if sc > best_sc {
                    best_sc = sc;
                    best_id = v as u32;
                }
            }
            (best_id, best_sc)
        };
        if self.pool.n_threads <= 1 {
            return score_range(0, VOCAB_SIZE).0;
        }
        let n_chunks = self.pool.n_threads * 2;
        let chunk = (VOCAB_SIZE + n_chunks - 1) / n_chunks;
        let mut parts = vec![(0u32, f32::NEG_INFINITY); n_chunks];
        let parts_ptr = parts.as_mut_ptr() as usize;
        self.pool.parallel_for(n_chunks, &|ci: usize| {
            let st = ci * chunk;
            let en = (st + chunk).min(VOCAB_SIZE);
            if st < en {
                let res = score_range(st, en);
                unsafe { *(parts_ptr as *mut (u32, f32)).add(ci) = res; }
            }
        });
        parts.into_iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).map(|x| x.0).unwrap_or(0)
    }
    fn forward_token_buf(
        &self,
        tok: u32,
        pos: usize,
        k_cache: &mut [Vec<f32>],
        v_cache: &mut [Vec<f32>],
        sb: &mut ScratchBuf,
        need_logits: bool,
    ) -> Option<u32> {
        let tid = (tok as usize).min(VOCAB_SIZE - 1);
        let es = self.emb_sc[tid];
        let erow = &self.emb_i8[tid * D_MODEL..(tid + 1) * D_MODEL];
        for j in 0..D_MODEL { sb.x[j] = (erow[j] as f32) * es; }
        let inv_sqrt_d = 1.0f32 / (HEAD_DIM as f32).sqrt();
        let group = N_HQ / N_HKV; // 6
        let use_avx2 = self.use_avx2;
        for (li, ly) in self.layers.iter().enumerate() {
            Self::rms_norm(&sb.x, &ly.in_norm, &mut sb.xn);
            sb.qx.pack_q4(&sb.xn);
            ly.wq.forward_fast(&sb.xn, &sb.qx, &mut sb.q, &self.pool, use_avx2);
            ly.wk.forward_fast(&sb.xn, &sb.qx, &mut sb.k, &self.pool, use_avx2);
            ly.wv.forward_fast(&sb.xn, &sb.qx, &mut sb.v, &self.pool, use_avx2);
            self.apply_rope(&mut sb.q, N_HQ, pos);
            self.apply_rope(&mut sb.k, N_HKV, pos);
            k_cache[li][pos * KV_DIM..(pos + 1) * KV_DIM].copy_from_slice(&sb.k);
            v_cache[li][pos * KV_DIM..(pos + 1) * KV_DIM].copy_from_slice(&sb.v);
            let kc = &k_cache[li];
            let vc = &v_cache[li];
            for hq in 0..N_HQ {
                let hkv = hq / group;
                let qh = &sb.q[hq * HEAD_DIM..(hq + 1) * HEAD_DIM];
                let mut mx = f32::NEG_INFINITY;
                for t in 0..=pos {
                    let kh = &kc[t * KV_DIM + hkv * HEAD_DIM..t * KV_DIM + (hkv + 1) * HEAD_DIM];
                    let mut d = 0.0f32;
                    for j in 0..HEAD_DIM { d += qh[j] * kh[j]; }
                    let sc = d * inv_sqrt_d;
                    sb.scores[t] = sc;
                    if sc > mx { mx = sc; }
                }
                let mut sw = 0.0f32;
                for t in 0..=pos {
                    let w = (sb.scores[t] - mx).exp();
                    sb.scores[t] = w;
                    sw += w;
                }
                let inv_sw = if sw > 0.0 { 1.0 / sw } else { 0.0 };
                let ah = &mut sb.attn[hq * HEAD_DIM..(hq + 1) * HEAD_DIM];
                for j in 0..HEAD_DIM { ah[j] = 0.0; }
                for t in 0..=pos {
                    let wt = sb.scores[t] * inv_sw;
                    let vh = &vc[t * KV_DIM + hkv * HEAD_DIM..t * KV_DIM + (hkv + 1) * HEAD_DIM];
                    for j in 0..HEAD_DIM { ah[j] += wt * vh[j]; }
                }
            }
            sb.qx.pack_q4(&sb.attn);
            ly.wo.forward_fast(&sb.attn, &sb.qx, &mut sb.o, &self.pool, use_avx2);
            for j in 0..D_MODEL { sb.x[j] += sb.o[j]; }
            Self::rms_norm(&sb.x, &ly.post_norm, &mut sb.xn);
            sb.qx.pack_q4(&sb.xn);
            ly.wg.forward_fast(&sb.xn, &sb.qx, &mut sb.gate, &self.pool, use_avx2);
            ly.wu.forward_fast(&sb.xn, &sb.qx, &mut sb.up, &self.pool, use_avx2);
            for j in 0..FFN_DIM {
                let g = sb.gate[j];
                let silu = g / (1.0 + (-g).exp());
                sb.gate[j] = silu * sb.up[j];
            }
            sb.qx.pack_q4(&sb.gate);
            ly.wd.forward_fast(&sb.gate, &sb.qx, &mut sb.o, &self.pool, use_avx2);
            for j in 0..D_MODEL { sb.x[j] += sb.o[j]; }
        }
        if !need_logits { return None; }
        Self::rms_norm(&sb.x, &self.final_norm, &mut sb.xn);
        Some(self.lm_head_argmax(&sb.xn, &mut sb.qx))
    }
    fn prefill_batch(
        &self,
        toks: &[u32],
        start_pos: usize,
        k_cache: &mut [Vec<f32>],
        v_cache: &mut [Vec<f32>],
        sb: &mut ScratchBuf,
        need_last_logits: bool,
    ) -> Option<u32> {
        let mut v = self.prefill_batch_logits(toks, start_pos, k_cache, v_cache, sb, need_last_logits, false);
        v.pop()
    }
    fn prefill_batch_logits(
        &self,
        toks: &[u32],
        start_pos: usize,
        k_cache: &mut [Vec<f32>],
        v_cache: &mut [Vec<f32>],
        sb: &mut ScratchBuf,
        need_last_logits: bool,
        all_logits: bool,
    ) -> Vec<u32> {
        let batch = toks.len();
        if batch == 0 { return Vec::new(); }
        let mut x_b = vec![0.0f32; batch * D_MODEL];
        let mut xn_b = vec![0.0f32; batch * D_MODEL];
        let mut q_b = vec![0.0f32; batch * D_MODEL];
        let mut k_b = vec![0.0f32; batch * KV_DIM];
        let mut v_b = vec![0.0f32; batch * KV_DIM];
        let mut attn_b = vec![0.0f32; batch * D_MODEL];
        let mut o_b = vec![0.0f32; batch * D_MODEL];
        let mut gate_b = vec![0.0f32; batch * FFN_DIM];
        let mut up_b = vec![0.0f32; batch * FFN_DIM];
        let mut qxs: Vec<QuantX> = (0..batch).map(|_| QuantX::new(FFN_DIM)).collect();
        for (b, &tok) in toks.iter().enumerate() {
            let tid = (tok as usize).min(VOCAB_SIZE - 1);
            let es = self.emb_sc[tid];
            let erow = &self.emb_i8[tid * D_MODEL..(tid + 1) * D_MODEL];
            let dst = &mut x_b[b * D_MODEL..(b + 1) * D_MODEL];
            for j in 0..D_MODEL { dst[j] = (erow[j] as f32) * es; }
        }
        let inv_sqrt_d = 1.0f32 / (HEAD_DIM as f32).sqrt();
        let group = N_HQ / N_HKV; // 6
        let use_avx2 = self.use_avx2;
        for (li, ly) in self.layers.iter().enumerate() {
            for b in 0..batch {
                Self::rms_norm(&x_b[b * D_MODEL..(b + 1) * D_MODEL], &ly.in_norm, &mut xn_b[b * D_MODEL..(b + 1) * D_MODEL]);
                qxs[b].pack_q4(&xn_b[b * D_MODEL..(b + 1) * D_MODEL]);
            }
            ly.wq.forward_batch(&xn_b, &qxs, &mut q_b, batch, &self.pool, use_avx2);
            ly.wk.forward_batch(&xn_b, &qxs, &mut k_b, batch, &self.pool, use_avx2);
            ly.wv.forward_batch(&xn_b, &qxs, &mut v_b, batch, &self.pool, use_avx2);
            for b in 0..batch {
                let pos = start_pos + b;
                self.apply_rope(&mut q_b[b * D_MODEL..(b + 1) * D_MODEL], N_HQ, pos);
                self.apply_rope(&mut k_b[b * KV_DIM..(b + 1) * KV_DIM], N_HKV, pos);
                k_cache[li][pos * KV_DIM..(pos + 1) * KV_DIM].copy_from_slice(&k_b[b * KV_DIM..(b + 1) * KV_DIM]);
                v_cache[li][pos * KV_DIM..(pos + 1) * KV_DIM].copy_from_slice(&v_b[b * KV_DIM..(b + 1) * KV_DIM]);
            }
            let kc = &k_cache[li];
            let vc = &v_cache[li];
            for b in 0..batch {
                let pos = start_pos + b;
                let qb = &q_b[b * D_MODEL..(b + 1) * D_MODEL];
                let ab = &mut attn_b[b * D_MODEL..(b + 1) * D_MODEL];
                for hq in 0..N_HQ {
                    let hkv = hq / group;
                    let qh = &qb[hq * HEAD_DIM..(hq + 1) * HEAD_DIM];
                    let mut mx = f32::NEG_INFINITY;
                    for t in 0..=pos {
                        let kh = &kc[t * KV_DIM + hkv * HEAD_DIM..t * KV_DIM + (hkv + 1) * HEAD_DIM];
                        let mut d = 0.0f32;
                        for j in 0..HEAD_DIM { d += qh[j] * kh[j]; }
                        let sc = d * inv_sqrt_d;
                        sb.scores[t] = sc;
                        if sc > mx { mx = sc; }
                    }
                    let mut sw = 0.0f32;
                    for t in 0..=pos {
                        let w = (sb.scores[t] - mx).exp();
                        sb.scores[t] = w;
                        sw += w;
                    }
                    let inv_sw = if sw > 0.0 { 1.0 / sw } else { 0.0 };
                    let ah = &mut ab[hq * HEAD_DIM..(hq + 1) * HEAD_DIM];
                    for j in 0..HEAD_DIM { ah[j] = 0.0; }
                    for t in 0..=pos {
                        let wt = sb.scores[t] * inv_sw;
                        let vh = &vc[t * KV_DIM + hkv * HEAD_DIM..t * KV_DIM + (hkv + 1) * HEAD_DIM];
                        for j in 0..HEAD_DIM { ah[j] += wt * vh[j]; }
                    }
                }
                qxs[b].pack_q4(ab);
            }
            ly.wo.forward_batch(&attn_b, &qxs, &mut o_b, batch, &self.pool, use_avx2);
            for j in 0..batch * D_MODEL { x_b[j] += o_b[j]; }
            for b in 0..batch {
                Self::rms_norm(&x_b[b * D_MODEL..(b + 1) * D_MODEL], &ly.post_norm, &mut xn_b[b * D_MODEL..(b + 1) * D_MODEL]);
                qxs[b].pack_q4(&xn_b[b * D_MODEL..(b + 1) * D_MODEL]);
            }
            ly.wg.forward_batch(&xn_b, &qxs, &mut gate_b, batch, &self.pool, use_avx2);
            ly.wu.forward_batch(&xn_b, &qxs, &mut up_b, batch, &self.pool, use_avx2);
            for j in 0..batch * FFN_DIM {
                let g = gate_b[j];
                let silu = g / (1.0 + (-g).exp());
                gate_b[j] = silu * up_b[j];
            }
            for b in 0..batch {
                qxs[b].pack_q4(&gate_b[b * FFN_DIM..(b + 1) * FFN_DIM]);
            }
            ly.wd.forward_batch(&gate_b, &qxs, &mut o_b, batch, &self.pool, use_avx2);
            for j in 0..batch * D_MODEL { x_b[j] += o_b[j]; }
        }
        if all_logits {
            return (0..batch).map(|b| {
                Self::rms_norm(&x_b[b * D_MODEL..(b + 1) * D_MODEL], &self.final_norm, &mut sb.xn);
                self.lm_head_argmax(&sb.xn, &mut sb.qx)
            }).collect();
        }
        if !need_last_logits { return Vec::new(); }
        Self::rms_norm(&x_b[(batch - 1) * D_MODEL..batch * D_MODEL], &self.final_norm, &mut sb.xn);
        vec![self.lm_head_argmax(&sb.xn, &mut sb.qx)]
    }
    pub fn generate_with_context(&self, prompt: &str, context: &str, max_new: usize) -> (String, usize, usize, u128, u128, u128) {
        let t0 = Instant::now();
        let formatted = if prompt.contains("<|im_start|>") {
            prompt.to_string()
        } else if !context.trim().is_empty() {
            format!(
                "<|im_start|>system\nK12 facts (use if relevant):\n{context}<|im_end|>\n<|im_start|>user\n{prompt}<|im_end|>\n<|im_start|>assistant\n"
            )
        } else {
            format!("<|im_start|>user\n{prompt}<|im_end|>\n<|im_start|>assistant\n")
        };
        let mut ptoks = self.tok.encode(&formatted);
        if ptoks.is_empty() { ptoks.push(TOK_IM_START); }
        let max_p = MAX_SEQ.saturating_sub(max_new.max(1) + 2).max(1);
        if ptoks.len() > max_p { ptoks = ptoks[ptoks.len() - max_p..].to_vec(); }
        let n_p = ptoks.len();
        let mut k_cache = vec![vec![0.0f32; MAX_SEQ * KV_DIM]; N_LAYERS];
        let mut v_cache = vec![vec![0.0f32; MAX_SEQ * KV_DIM]; N_LAYERS];
        let mut sb = ScratchBuf::new();
        const PREFILL_CHUNK: usize = 16;
        let mut next_tok = 0u32;
        let mut st = 0usize;
        while st < n_p {
            let en = (st + PREFILL_CHUNK).min(n_p);
            if let Some(nt) = self.prefill_batch(&ptoks[st..en], st, &mut k_cache, &mut v_cache, &mut sb, en == n_p) {
                next_tok = nt;
            }
            st = en;
        }
        let prefill_ms = t0.elapsed().as_millis();
        let td = Instant::now();
        let mut gen = Vec::with_capacity(max_new);
        let mut hist = ptoks;
        let cap = max_new.min(MAX_SEQ.saturating_sub(n_p));
        let mut step = 0usize;
        while step < cap {
            if next_tok == TOK_IM_END || next_tok == TOK_EOS { break; }
            gen.push(next_tok);
            hist.push(next_tok);
            step += 1;
            if step >= cap { break; }
            let draft = speculative_ngram_propose(&hist, 4);
            if draft.len() >= 2 && step + draft.len() <= cap {
                let mut bt = Vec::with_capacity(1 + draft.len());
                bt.push(next_tok);
                bt.extend_from_slice(&draft);
                let ver = self.prefill_batch_logits(&bt, n_p + step - 1, &mut k_cache, &mut v_cache, &mut sb, true, true);
                let mut acc = 0usize;
                let mut nt = ver[0];
                for i in 0..draft.len() {
                    if ver[i] == draft[i] {
                        if draft[i] == TOK_IM_END || draft[i] == TOK_EOS { nt = draft[i]; break; }
                        gen.push(draft[i]);
                        hist.push(draft[i]);
                        acc += 1;
                        nt = ver[i + 1];
                    } else { nt = ver[i]; break; }
                }
                step += acc;
                next_tok = nt;
            } else {
                next_tok = self.forward_token_buf(next_tok, n_p + step - 1, &mut k_cache, &mut v_cache, &mut sb, true).unwrap_or(TOK_EOS);
            }
        }
        let decode_ms = td.elapsed().as_millis();
        let total_ms = t0.elapsed().as_millis();
        let txt = self.tok.decode_tokens(&gen);
        (txt.trim().to_string(), n_p, gen.len(), total_ms, prefill_ms, decode_ms)
    }
}
pub fn default_llm_dir() -> PathBuf {
    if let Ok(d) = std::env::var("K12_LLM_DIR") {
        if !d.trim().is_empty() { return PathBuf::from(d); }
    }
    PathBuf::from("/opt/k12-pure")
}
fn llm_err_json(msg: &str) -> String {
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(false));
    m.insert("model".into(), GridVal::Str("TF12-v10-1.5B-HQ4-LoRA".into()));
    m.insert("zero_python".into(), GridVal::Bool(true));
    m.insert("error".into(), GridVal::Str(msg.to_string()));
    GridVal::map(m).to_json()
}
pub fn handle_llm_json(req_json: &str, model_opt: &mut Option<Tf12V10>, dir: &Path) -> String {
    let parsed = match json_parse(req_json) {
        Ok(GridVal::Map(m)) => m,
        _ => return llm_err_json("bad_json"),
    };
    let prompt = parsed.get("prompt").map(|v| v.as_str_owned()).unwrap_or_default();
    if prompt.trim().is_empty() {
        return llm_err_json("empty_prompt");
    }
    let max_tok = parsed.get("max_tokens").map(|v| v.as_i64()).unwrap_or(48).clamp(1, 160) as usize;
    let context = parsed.get("context").map(|v| v.as_str_owned()).unwrap_or_default();
    let rag_hits = parsed.get("rag_hits").map(|v| v.as_i64()).unwrap_or(0);
    let rag_sources = parsed.get("rag_sources").cloned().unwrap_or_else(|| GridVal::list(vec![]));
    if model_opt.is_none() {
        match Tf12V10::load(dir) {
            Ok(mdl) => *model_opt = Some(mdl),
            Err(e) => return llm_err_json(&e),
        }
    }
    let mdl = model_opt.as_ref().unwrap();
    let (txt, pt, gt, ms, prefill_ms, decode_ms) = mdl.generate_with_context(&prompt, &context, max_tok);
    let tps = if ms > 0 { ((gt as f64) * 1000.0 / (ms as f64) * 100.0).round() / 100.0 } else { 0.0 };
    let dec_tps = if decode_ms > 0 && gt > 1 { (((gt - 1) as f64) * 1000.0 / (decode_ms as f64) * 100.0).round() / 100.0 } else { 0.0 };
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(true));
    m.insert("model".into(), GridVal::Str("TF12-v10-1.5B-HQ4-LoRA".into()));
    m.insert("simd".into(), GridVal::Str(mdl.simd_name().into()));
    m.insert("text".into(), GridVal::Str(txt));
    m.insert("prompt_tokens".into(), GridVal::Int(pt as i64));
    m.insert("gen_tokens".into(), GridVal::Int(gt as i64));
    m.insert("elapsed_ms".into(), GridVal::Int(ms as i64));
    m.insert("prefill_ms".into(), GridVal::Int(prefill_ms as i64));
    m.insert("decode_ms".into(), GridVal::Int(decode_ms as i64));
    m.insert("tok_per_s".into(), GridVal::Float(tps));
    m.insert("decode_tok_per_s".into(), GridVal::Float(dec_tps));
    m.insert("rag_used".into(), GridVal::Bool(!context.trim().is_empty()));
    m.insert("rag_hits".into(), GridVal::Int(rag_hits));
    m.insert("rag_sources".into(), rag_sources);
    m.insert("zero_python".into(), GridVal::Bool(true));
    GridVal::map(m).to_json()
}
fn now_secs_u64() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
pub fn run_llm_worker(model_dir: &Path, idle_secs: u64) {
    let last_req = Arc::new(AtomicU64::new(now_secs_u64()));
    let busy = Arc::new(AtomicBool::new(false));
    if idle_secs > 0 {
        let lr = Arc::clone(&last_req);
        let bz = Arc::clone(&busy);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(5));
            if !bz.load(Ordering::Acquire) && now_secs_u64().saturating_sub(lr.load(Ordering::Acquire)) >= idle_secs {
                std::process::exit(0);
            }
        });
    }
    let mut model_opt: Option<Tf12V10> = None;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else { break; };
        let req = line.trim();
        if req.is_empty() { continue; }
        busy.store(true, Ordering::Release);
        last_req.store(now_secs_u64(), Ordering::Release);
        let resp = handle_llm_json(req, &mut model_opt, model_dir);
        last_req.store(now_secs_u64(), Ordering::Release);
        busy.store(false, Ordering::Release);
        if writeln!(out, "{resp}").is_err() || out.flush().is_err() {
            break;
        }
    }
}
pub fn bench_simd_q4_i8() -> String {
    const ROWS: usize = 256;
    const IN_DIM: usize = 1536;
    const RB: usize = IN_DIM / 2;
    const ITERS: usize = 16;
    let mut q4 = vec![0u8; ROWS * RB];
    let mut xe = vec![0i8; RB];
    let mut xo = vec![0i8; RB];
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    let mut next_u8 = || -> u8 {
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        (s >> 24) as u8
    };
    for b in &mut q4 { *b = next_u8(); }
    let mut sum_xq = 0i32;
    for i in 0..RB {
        let e = ((next_u8() as i32) % 255) - 127;
        let o = ((next_u8() as i32) % 255) - 127;
        xe[i] = e as i8;
        xo[i] = o as i8;
        sum_xq += e + o;
    }
    #[cfg(target_arch = "x86_64")]
    let fast = std::is_x86_feature_detected!("avx2");
    #[cfg(target_arch = "aarch64")]
    let fast = std::arch::is_aarch64_feature_detected!("dotprod");
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let fast = false;
    let backend = simd_backend_name(fast);
    let mut exact = true;
    for r in 0..ROWS {
        let rb = &q4[r * RB..(r + 1) * RB];
        let ref_v = q4_dot_i8_scalar(rb, &xe, &xo, sum_xq);
        let simd_v = {
            #[cfg(target_arch = "x86_64")]
            { if fast { unsafe { q4_dot_i8_avx2(rb, &xe, &xo, sum_xq) } } else { ref_v } }
            #[cfg(target_arch = "aarch64")]
            { if fast { unsafe { q4_dot_i8_neon_dotprod(rb, &xe, &xo, sum_xq) } } else { unsafe { q4_dot_i8_neon(rb, &xe, &xo, sum_xq) } } }
            #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
            { ref_v }
        };
        if ref_v != simd_v { exact = false; break; }
    }
    let t0 = Instant::now();
    let mut acc_sc = 0i64;
    for _ in 0..ITERS {
        for r in 0..ROWS {
            let rb = std::hint::black_box(&q4[r * RB..(r + 1) * RB]);
            acc_sc = acc_sc.wrapping_add(q4_dot_i8_scalar(rb, std::hint::black_box(&xe), std::hint::black_box(&xo), sum_xq) as i64);
        }
    }
    std::hint::black_box(acc_sc);
    let sc_us = t0.elapsed().as_micros().max(1) as f64;
    let t1 = Instant::now();
    let mut acc_si = 0i64;
    for _ in 0..ITERS {
        for r in 0..ROWS {
            let rb = std::hint::black_box(&q4[r * RB..(r + 1) * RB]);
            let xe_b = std::hint::black_box(&xe);
            let xo_b = std::hint::black_box(&xo);
            let v = {
                #[cfg(target_arch = "x86_64")]
                { if fast { unsafe { q4_dot_i8_avx2(rb, xe_b, xo_b, sum_xq) } } else { q4_dot_i8_scalar(rb, xe_b, xo_b, sum_xq) } }
                #[cfg(target_arch = "aarch64")]
                { if fast { unsafe { q4_dot_i8_neon_dotprod(rb, xe_b, xo_b, sum_xq) } } else { unsafe { q4_dot_i8_neon(rb, xe_b, xo_b, sum_xq) } } }
                #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
                { q4_dot_i8_scalar(rb, xe_b, xo_b, sum_xq) }
            };
            acc_si = acc_si.wrapping_add(v as i64);
        }
    }
    std::hint::black_box(acc_si);
    let si_us = t1.elapsed().as_micros().max(1) as f64;
    let exact_acc = acc_sc == acc_si;
    let speedup = ((sc_us / si_us) * 100.0).round() / 100.0;
    format!(
        "{{\"backend\":\"{backend}\",\"exact_match\":{},\"rows\":{ROWS},\"in_dim\":{IN_DIM},\"iters\":{ITERS},\"scalar_us\":{},\"simd_us\":{},\"speedup_x\":{speedup:.2}}}",
        exact && exact_acc, sc_us as u64, si_us as u64
    )
}
pub fn speculative_ngram_propose(history: &[u32], max_draft: usize) -> Vec<u32> {
    let hl = history.len();
    for n in [3usize, 2usize] {
        if hl <= n { continue; }
        let pat = &history[hl - n..];
        let mut i = hl - n;
        while i >= 1 {
            i -= 1;
            if i + n < hl && &history[i..i + n] == pat {
                let s = i + n;
                return history[s..(s + max_draft).min(hl - 1)].to_vec();
            }
        }
    }
    Vec::new()
}
pub fn bench_speculative_ngram() -> String {
    let motif: [u32; 8] = [10, 21, 32, 43, 54, 65, 76, 87];
    let mut seq = Vec::with_capacity(256);
    for i in 0..256usize { seq.push(if i % 19 == 0 { 100 + (i as u32 % 7) } else { motif[i % motif.len()] }); }
    let mut hist = seq[..16].to_vec();
    let (mut out, mut drafted, mut accepted, mut fwds) = (hist.clone(), 0usize, 0usize, 0usize);
    let mut p = 16usize;
    while p < seq.len() {
        let d = speculative_ngram_propose(&hist, 4);
        fwds += 1;
        let next = seq[p];
        if d.len() >= 2 && p + 1 < seq.len() {
            let take = d.len().min(seq.len() - p);
            drafted += take;
            let mut acc = 0usize;
            for j in 0..take {
                if d[j] == seq[p + j] { out.push(d[j]); hist.push(d[j]); acc += 1; } else { break; }
            }
            accepted += acc;
            p += acc;
            if p < seq.len() { let b = seq[p]; out.push(b); hist.push(b); p += 1; }
        } else {
            out.push(next); hist.push(next); p += 1;
        }
    }
    let exact = out == seq;
    let gen_n = seq.len() - 16;
    let saved = gen_n.saturating_sub(fwds);
    let rate = if drafted > 0 { (accepted as f64 / drafted as f64 * 100.0).round() / 100.0 } else { 0.0 };
    format!("{{\"ok\":{exact},\"exact_match\":{exact},\"tokens\":{gen_n},\"drafted\":{drafted},\"accepted\":{accepted},\"accept_rate\":{rate:.2},\"forward_passes\":{fwds},\"forward_passes_saved\":{saved}}}")
}
