//! K12 Pure-Grid Portable VM (`std`-only, zero external crates).
//! Builds cleanly on native platforms and `wasm32-unknown-unknown`.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};
pub const GRID_MAX_BYTES: usize = 12_288;
const PHI: f64 = 1.618_033_988_75;
const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3]]);
        }
        for i in 16..64 {
            let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);
            let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K256[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) { *slot = slot.wrapping_add(delta); }
    }
    let mut out = [0u8; 32];
    for i in 0..8 { out[i*4..i*4+4].copy_from_slice(&h[i].to_be_bytes()); }
    out
}
pub fn sha256_hex(s: &str) -> String {
    let mut out = String::with_capacity(64);
    for b in sha256_bytes(s.as_bytes()) { out.push_str(&format!("{b:02x}")); }
    out
}
pub fn sha256_bytes_hex(data: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for b in sha256_bytes(data) { out.push_str(&format!("{b:02x}")); }
    out
}
pub fn b64_encode(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for ch in data.chunks(3) {
        let b0 = ch[0] as u32;
        let b1 = if ch.len() > 1 { ch[1] as u32 } else { 0 };
        let b2 = if ch.len() > 2 { ch[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if ch.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if ch.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}
pub fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut vals = Vec::with_capacity(s.len());
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62, b'/' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err("bad b64".into()),
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for ch in vals.chunks(4) {
        if ch.len() < 2 { break; }
        out.push((ch[0] << 2) | (ch[1] >> 4));
        if ch.len() > 2 { out.push((ch[1] << 4) | (ch[2] >> 2)); }
        if ch.len() > 3 { out.push((ch[2] << 6) | ch[3]); }
    }
    Ok(out)
}
fn hex_to_32(hex: &str) -> Result<[u8; 32], String> {
    if hex.len() != 64 { return Err("bad sha256 len".into()); }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&hex[i*2..i*2+2], 16).map_err(|_| "bad hex".to_string())?;
    }
    Ok(out)
}
#[derive(Clone, Debug, Default)]
pub struct UnifiedLexicon {
    pub words: Vec<String>,
    pub index: HashMap<String, u32>,
    pub total_refs: usize,
    pub raw_bytes: usize,
}
impl UnifiedLexicon {
    pub fn ensure_index(&mut self) {
        if self.index.is_empty() && !self.words.is_empty() {
            self.index.reserve(self.words.len());
            for (i, w) in self.words.iter().enumerate() { self.index.insert(w.clone(), i as u32); }
        }
    }
    pub fn intern(&mut self, w: &str) -> u32 {
        self.ensure_index();
        self.total_refs += 1;
        self.raw_bytes += w.len();
        if let Some(&id) = self.index.get(w) { return id; }
        let id = self.words.len() as u32;
        self.index.insert(w.to_string(), id);
        self.words.push(w.to_string());
        id
    }
    pub fn word(&self, id: u32) -> &str { self.words.get(id as usize).map(|s| s.as_str()).unwrap_or("") }
    pub fn stats_val(&self) -> GridVal {
        let unique_bytes: usize = self.words.iter().map(|w| w.len()).sum();
        let interned_bytes = unique_bytes + self.total_refs * 2;
        let ratio = if self.words.is_empty() { 1.0 } else { ((self.total_refs as f64) / (self.words.len() as f64) * 1000.0).round() / 1000.0 };
        let mut m = BTreeMap::new();
        m.insert("unique_words".into(), GridVal::Int(self.words.len() as i64));
        m.insert("total_refs".into(), GridVal::Int(self.total_refs as i64));
        m.insert("dedup_ratio".into(), GridVal::Float(ratio));
        m.insert("raw_bytes".into(), GridVal::Int(self.raw_bytes as i64));
        m.insert("unique_bytes".into(), GridVal::Int(unique_bytes as i64));
        m.insert("interned_bytes".into(), GridVal::Int(interned_bytes as i64));
        GridVal::map(m)
    }
}
fn tokenize_lossless(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = src.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            let mut end = i + ch.len_utf8();
            while let Some(&(j, c2)) = chars.peek() {
                if c2.is_ascii_alphanumeric() || c2 == '_' { end = j + c2.len_utf8(); chars.next(); } else { break; }
            }
            out.push(src[i..end].to_string());
        } else {
            out.push(ch.to_string());
        }
    }
    out
}
#[derive(Clone, Debug)]
pub struct ClosureVal {
    pub arity: usize,
    pub frame_size: usize,
    pub captured: Vec<(usize, GridVal)>,
    pub body: Arc<Vec<Expr>>,
    pub grid_id: String,
}
#[derive(Clone, Debug)]
pub enum GridVal {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Arc<Vec<GridVal>>),
    Map(Arc<BTreeMap<String, GridVal>>),
    Closure(Arc<ClosureVal>),
}
impl GridVal {
    #[inline] pub fn list(xs: Vec<GridVal>) -> Self { GridVal::List(Arc::new(xs)) }
    #[inline] pub fn map(m: BTreeMap<String, GridVal>) -> Self { GridVal::Map(Arc::new(m)) }
    pub fn as_f64(&self) -> f64 {
        match self {
            GridVal::Int(i) => *i as f64,
            GridVal::Float(f) => *f,
            GridVal::Bool(b) => if *b { 1.0 } else { 0.0 },
            GridVal::Str(s) => s.trim().parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        }
    }
    pub fn as_i64(&self) -> i64 {
        match self {
            GridVal::Int(i) => *i,
            GridVal::Float(f) => *f as i64,
            GridVal::Bool(b) => if *b { 1 } else { 0 },
            GridVal::Str(s) => s.trim().parse::<i64>().unwrap_or(0),
            _ => 0,
        }
    }
    pub fn as_bool(&self) -> bool {
        match self {
            GridVal::Null => false,
            GridVal::Bool(b) => *b,
            GridVal::Int(i) => *i != 0,
            GridVal::Float(f) => *f != 0.0 && !f.is_nan(),
            GridVal::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    pub fn as_str_owned(&self) -> String {
        match self {
            GridVal::Str(s) => s.clone(),
            GridVal::Int(i) => i.to_string(),
            GridVal::Float(f) => if (f - f.round()).abs() < 1e-12 && f.abs() < 1e15 { format!("{}", f.round() as i64) } else { f.to_string() },
            GridVal::Bool(b) => if *b { "true".into() } else { "false".into() },
            GridVal::Null => "null".into(),
            _ => self.to_json(),
        }
    }
    pub fn deep_eq(&self, other: &GridVal) -> bool {
        match (self, other) {
            (GridVal::Null, GridVal::Null) => true,
            (GridVal::Bool(a), GridVal::Bool(b)) => a == b,
            (GridVal::Int(a), GridVal::Int(b)) => a == b,
            (GridVal::Float(a), GridVal::Float(b)) => (a - b).abs() < 1e-9,
            (GridVal::Int(a), GridVal::Float(b)) | (GridVal::Float(b), GridVal::Int(a)) => ((*a as f64) - b).abs() < 1e-9,
            (GridVal::Str(a), GridVal::Str(b)) => a == b,
            (GridVal::List(a), GridVal::List(b)) => Arc::ptr_eq(a, b) || (a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.deep_eq(y))),
            (GridVal::Map(a), GridVal::Map(b)) => Arc::ptr_eq(a, b) || (a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).map(|ov| v.deep_eq(ov)).unwrap_or(false))),
            _ => false,
        }
    }
    pub fn to_json(&self) -> String {
        match self {
            GridVal::Null => "null".into(),
            GridVal::Bool(b) => if *b { "true".into() } else { "false".into() },
            GridVal::Int(i) => i.to_string(),
            GridVal::Float(f) => if f.is_finite() {
                if (f - f.round()).abs() < 1e-12 && f.abs() < 1e15 { format!("{}", f.round() as i64) } else { format!("{f}") }
            } else { "null".into() },
            GridVal::Str(s) => json_quote(s),
            GridVal::List(xs) => format!("[{}]", xs.iter().map(|x| x.to_json()).collect::<Vec<_>>().join(",")),
            GridVal::Map(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}:{}", json_quote(k), v.to_json())).collect::<Vec<_>>().join(",")),
            GridVal::Closure(_) => "\"<closure>\"".into(),
        }
    }
}
fn encode_val(v: &GridVal, out: &mut Vec<u8>) {
    match v {
        GridVal::Null | GridVal::Closure(_) => out.push(0),
        GridVal::Bool(b) => { out.push(1); out.push(if *b { 1 } else { 0 }); }
        GridVal::Int(i) => { out.push(2); out.extend_from_slice(&i.to_le_bytes()); }
        GridVal::Float(f) => { out.push(3); out.extend_from_slice(&f.to_le_bytes()); }
        GridVal::Str(s) => {
            out.push(4);
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        GridVal::List(xs) => {
            out.push(5);
            out.extend_from_slice(&(xs.len() as u32).to_le_bytes());
            for x in xs.iter() { encode_val(x, out); }
        }
        GridVal::Map(m) => {
            out.push(6);
            out.extend_from_slice(&(m.len() as u32).to_le_bytes());
            for (k, val) in m.iter() {
                out.extend_from_slice(&(k.len() as u32).to_le_bytes());
                out.extend_from_slice(k.as_bytes());
                encode_val(val, out);
            }
        }
    }
}
fn decode_val(buf: &[u8], off: &mut usize, depth: usize) -> Result<GridVal, String> {
    if depth > 64 { return Err("binary val too deep".into()); }
    if *off >= buf.len() { return Err("truncated binary val".into()); }
    let tag = buf[*off]; *off += 1;
    let need = |o: usize, n: usize| if o + n > buf.len() { Err("truncated K12F state".to_string()) } else { Ok(()) };
    match tag {
        0 => Ok(GridVal::Null),
        1 => { need(*off, 1)?; let b = buf[*off] != 0; *off += 1; Ok(GridVal::Bool(b)) }
        2 => { need(*off, 8)?; let v = i64::from_le_bytes(buf[*off..*off+8].try_into().unwrap()); *off += 8; Ok(GridVal::Int(v)) }
        3 => { need(*off, 8)?; let v = f64::from_le_bytes(buf[*off..*off+8].try_into().unwrap()); *off += 8; Ok(GridVal::Float(v)) }
        4 => {
            need(*off, 4)?; let l = u32::from_le_bytes(buf[*off..*off+4].try_into().unwrap()) as usize; *off += 4;
            need(*off, l)?; let s = String::from_utf8_lossy(&buf[*off..*off+l]).to_string(); *off += l;
            Ok(GridVal::Str(s))
        }
        5 => {
            need(*off, 4)?; let n = u32::from_le_bytes(buf[*off..*off+4].try_into().unwrap()) as usize; *off += 4;
            let mut xs = Vec::with_capacity(n.min(4096));
            for _ in 0..n { xs.push(decode_val(buf, off, depth + 1)?); }
            Ok(GridVal::list(xs))
        }
        6 => {
            need(*off, 4)?; let n = u32::from_le_bytes(buf[*off..*off+4].try_into().unwrap()) as usize; *off += 4;
            let mut m = BTreeMap::new();
            for _ in 0..n {
                need(*off, 4)?; let kl = u32::from_le_bytes(buf[*off..*off+4].try_into().unwrap()) as usize; *off += 4;
                need(*off, kl)?; let k = String::from_utf8_lossy(&buf[*off..*off+kl]).to_string(); *off += kl;
                let v = decode_val(buf, off, depth + 1)?;
                m.insert(k, v);
            }
            Ok(GridVal::map(m))
        }
        t => Err(format!("unknown binary val tag {t}")),
    }
}
pub fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
pub fn json_parse(s: &str) -> Result<GridVal, String> {
    struct P<'a> { b: &'a [u8], i: usize }
    impl<'a> P<'a> {
        fn ws(&mut self) { while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() { self.i += 1; } }
        fn parse_val(&mut self, depth: usize) -> Result<GridVal, String> {
            if depth > 64 { return Err("json too deep".into()); }
            self.ws();
            let &c = self.b.get(self.i).ok_or("json eof")?;
            match c {
                b'{' => {
                    self.i += 1;
                    let mut m = BTreeMap::new();
                    self.ws();
                    if self.b.get(self.i) == Some(&b'}') { self.i += 1; return Ok(GridVal::map(m)); }
                    loop {
                        self.ws();
                        let k = self.parse_str()?;
                        self.ws();
                        if self.b.get(self.i) != Some(&b':') { return Err("expected ':'".into()); }
                        self.i += 1;
                        let v = self.parse_val(depth + 1)?;
                        m.insert(k, v);
                        self.ws();
                        match self.b.get(self.i) {
                            Some(&b',') => self.i += 1,
                            Some(&b'}') => { self.i += 1; return Ok(GridVal::map(m)); }
                            _ => return Err("expected ',' or '}'".into()),
                        }
                    }
                }
                b'[' => {
                    self.i += 1;
                    let mut xs = Vec::new();
                    self.ws();
                    if self.b.get(self.i) == Some(&b']') { self.i += 1; return Ok(GridVal::list(xs)); }
                    loop {
                        xs.push(self.parse_val(depth + 1)?);
                        self.ws();
                        match self.b.get(self.i) {
                            Some(&b',') => self.i += 1,
                            Some(&b']') => { self.i += 1; return Ok(GridVal::list(xs)); }
                            _ => return Err("expected ',' or ']'".into()),
                        }
                    }
                }
                b'"' => Ok(GridVal::Str(self.parse_str()?)),
                b't' if self.b[self.i..].starts_with(b"true") => { self.i += 4; Ok(GridVal::Bool(true)) }
                b'f' if self.b[self.i..].starts_with(b"false") => { self.i += 5; Ok(GridVal::Bool(false)) }
                b'n' if self.b[self.i..].starts_with(b"null") => { self.i += 4; Ok(GridVal::Null) }
                b'-' | b'0'..=b'9' => {
                    let st = self.i;
                    while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'0'..=b'9' | b'.' | b'e' | b'E') { self.i += 1; }
                    let num_s = std::str::from_utf8(&self.b[st..self.i]).map_err(|_| "bad num")?;
                    if !num_s.contains('.') && !num_s.contains('e') && !num_s.contains('E') {
                        num_s.parse::<i64>().map(GridVal::Int).map_err(|e| e.to_string())
                    } else {
                        num_s.parse::<f64>().map(GridVal::Float).map_err(|e| e.to_string())
                    }
                }
                _ => Err(format!("unexpected json byte {}", c as char)),
            }
        }
        fn parse_str(&mut self) -> Result<String, String> {
            if self.b.get(self.i) != Some(&b'"') { return Err("expected '\"'".into()); }
            self.i += 1;
            let mut out = String::new();
            while self.i < self.b.len() {
                let c = self.b[self.i];
                if c == b'"' { self.i += 1; return Ok(out); }
                if c == b'\\' {
                    self.i += 1;
                    let esc = *self.b.get(self.i).ok_or("json str esc eof")?;
                    match esc {
                        b'"' => out.push('"'), b'\\' => out.push('\\'), b'/' => out.push('/'),
                        b'n' => out.push('\n'), b'r' => out.push('\r'), b't' => out.push('\t'),
                        b'b' => out.push('\x08'), b'f' => out.push('\x0c'),
                        b'u' if self.i + 4 < self.b.len() => {
                            let hex = std::str::from_utf8(&self.b[self.i+1..self.i+5]).unwrap_or("003f");
                            let cp = u32::from_str_radix(hex, 16).unwrap_or(0x3f);
                            out.push(char::from_u32(cp).unwrap_or('?'));
                            self.i += 4;
                        }
                        o => out.push(o as char),
                    }
                    self.i += 1;
                } else if c < 0x80 {
                    out.push(c as char);
                    self.i += 1;
                } else {
                    let w = if c & 0xE0 == 0xC0 { 2 } else if c & 0xF0 == 0xE0 { 3 } else if c & 0xF8 == 0xF0 { 4 } else { return Err("utf8 err".into()); };
                    let end = self.i + w;
                    let slice = self.b.get(self.i..end).ok_or("utf8 err")?;
                    let s = std::str::from_utf8(slice).map_err(|_| "utf8 err")?;
                    out.push_str(s);
                    self.i = end;
                }
            }
            Err("unterminated json string".into())
        }
    }
    P { b: s.as_bytes(), i: 0 }.parse_val(0)
}
#[derive(Clone, Debug)]
pub enum Sexp { Sym(String), Str(String), Int(i64), Float(f64), Bool(bool), Null, List(Vec<Sexp>) }
pub fn parse_sexp(src: &str) -> Result<Vec<Sexp>, String> {
    let bytes = src.as_bytes();
    let mut toks = Vec::new();
    let mut tags = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() { i += 1; continue; }
        if ch == ';' { while i < bytes.len() && bytes[i] != b'\n' { i += 1; } continue; }
        if ch == '(' { toks.push(Sexp::Null); tags.push(1u8); i += 1; continue; }
        if ch == ')' { toks.push(Sexp::Null); tags.push(2u8); i += 1; continue; }
        if ch == '"' {
            i += 1;
            let mut s = String::new();
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                    match bytes[i] { b'n' => s.push('\n'), b'r' => s.push('\r'), b't' => s.push('\t'), b'"' => s.push('"'), b'\\' => s.push('\\'), o => s.push(o as char) }
                    i += 1;
                } else {
                    let c = src[i..].chars().next().ok_or("utf8")?;
                    s.push(c); i += c.len_utf8();
                }
            }
            if i >= bytes.len() { return Err("unterminated string".into()); }
            i += 1; toks.push(Sexp::Str(s)); tags.push(0); continue;
        }
        let st = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b'(' | b')' | b'"' | b';') { i += 1; }
        let atom = &src[st..i];
        let node = match atom {
            "true" => Sexp::Bool(true),
            "false" => Sexp::Bool(false),
            "null" => Sexp::Null,
            _ if !atom.contains('.') && atom.parse::<i64>().is_ok() => Sexp::Int(atom.parse().unwrap()),
            _ if atom.contains('.') && atom.parse::<f64>().is_ok() => Sexp::Float(atom.parse().unwrap()),
            _ => Sexp::Sym(atom.to_string()),
        };
        toks.push(node); tags.push(0);
    }
    fn read_one(toks: &[Sexp], tags: &[u8], pos: &mut usize) -> Result<Sexp, String> {
        match tags.get(*pos) {
            Some(1) => {
                *pos += 1;
                let mut xs = Vec::new();
                while *pos < toks.len() && tags[*pos] != 2 { xs.push(read_one(toks, tags, pos)?); }
                if *pos >= toks.len() { return Err("unclosed '('".into()); }
                *pos += 1; Ok(Sexp::List(xs))
            }
            Some(2) => Err("unexpected ')'".into()),
            Some(_) => { let v = toks[*pos].clone(); *pos += 1; Ok(v) }
            None => Err("unexpected eof".into()),
        }
    }
    let mut pos = 0; let mut out = Vec::new();
    while pos < toks.len() { out.push(read_one(&toks, &tags, &mut pos)?); }
    Ok(out)
}
#[repr(u8)]
#[derive(Clone, Copy, Debug)]
pub enum OpId {
    List, MapOf, Add, Sub, Mul, Div, Rem, Pow, Sqrt, Abs, Min, Max, Clamp, Floor, Round,
    Sin, Cos, Exp, Log, Tanh, PhiFold, Vec12, Cosine, Dot, Matvec, MatvecT, VecAxpy, VecMul, OuterAdd, MatMul, MatSolve, MatNsSqrt,
    Eq, Ne, Lt, Le, Gt, Ge, Not, Len, Get, Set, Has, Keys, Vals, Push, Concat, Slice, SortBy,
    Map, Filter, Fold, Any, All, Contains, IndexOf, LastIndexOf, ExtractNums, EvalArith,
    Lower, Upper, Trim, Split, Join, StartsWith, Replace, Chars, CharCode, FromCharCode, Range,
    NowSecs, Str, Num, JsonParse, JsonStr, Sha256, Intern, Word, WordId, LexiconStats,
    CallGrid, GridData, GridSetData, GridMapGet, GridMapPut, GridMapPut2, GridSave, GridIds, GridMeta, GridSrc, GridDefine, TryGridDefine, GridDelete, HttpFetch, HttpFetchMany, UrlEncode,
    BlobPut, BlobGet, BlobList, BlobDel, FuzzyScan, FuzzyMaxsim,
}
const ALL_OPS: [OpId; 102] = [
    OpId::List, OpId::MapOf, OpId::Add, OpId::Sub, OpId::Mul, OpId::Div, OpId::Rem, OpId::Pow, OpId::Sqrt, OpId::Abs, OpId::Min, OpId::Max, OpId::Clamp, OpId::Floor, OpId::Round,
    OpId::Sin, OpId::Cos, OpId::Exp, OpId::Log, OpId::Tanh, OpId::PhiFold, OpId::Vec12, OpId::Cosine, OpId::Dot, OpId::Matvec, OpId::MatvecT, OpId::VecAxpy, OpId::VecMul, OpId::OuterAdd, OpId::MatMul, OpId::MatSolve, OpId::MatNsSqrt,
    OpId::Eq, OpId::Ne, OpId::Lt, OpId::Le, OpId::Gt, OpId::Ge, OpId::Not, OpId::Len, OpId::Get, OpId::Set, OpId::Has, OpId::Keys, OpId::Vals, OpId::Push, OpId::Concat, OpId::Slice, OpId::SortBy,
    OpId::Map, OpId::Filter, OpId::Fold, OpId::Any, OpId::All, OpId::Contains, OpId::IndexOf, OpId::LastIndexOf, OpId::ExtractNums, OpId::EvalArith,
    OpId::Lower, OpId::Upper, OpId::Trim, OpId::Split, OpId::Join, OpId::StartsWith, OpId::Replace, OpId::Chars, OpId::CharCode, OpId::FromCharCode, OpId::Range,
    OpId::NowSecs, OpId::Str, OpId::Num, OpId::JsonParse, OpId::JsonStr, OpId::Sha256, OpId::Intern, OpId::Word, OpId::WordId, OpId::LexiconStats,
    OpId::CallGrid, OpId::GridData, OpId::GridSetData, OpId::GridMapGet, OpId::GridMapPut, OpId::GridMapPut2, OpId::GridSave, OpId::GridIds, OpId::GridMeta, OpId::GridSrc, OpId::GridDefine, OpId::TryGridDefine, OpId::GridDelete, OpId::HttpFetch, OpId::HttpFetchMany, OpId::UrlEncode,
    OpId::BlobPut, OpId::BlobGet, OpId::BlobList, OpId::BlobDel, OpId::FuzzyScan, OpId::FuzzyMaxsim,
];
impl OpId {
    fn from_u8(b: u8) -> Result<Self, String> { ALL_OPS.get(b as usize).copied().ok_or_else(|| format!("bad op {b}")) }
    fn from_name(s: &str) -> Option<Self> {
        Some(match s {
            "list" => Self::List, "map-of" => Self::MapOf,
            "+" => Self::Add, "-" => Self::Sub, "*" => Self::Mul, "/" => Self::Div, "%" => Self::Rem,
            "pow" => Self::Pow, "sqrt" => Self::Sqrt, "abs" => Self::Abs, "min" => Self::Min, "max" => Self::Max,
            "clamp" => Self::Clamp, "floor" => Self::Floor, "round" => Self::Round,
            "sin" => Self::Sin, "cos" => Self::Cos, "exp" => Self::Exp, "log" => Self::Log, "tanh" => Self::Tanh,
            "phi-fold" => Self::PhiFold, "vec12" => Self::Vec12, "cosine" => Self::Cosine,
            "dot" => Self::Dot, "matvec" => Self::Matvec, "matvec-t" => Self::MatvecT,
            "vec-axpy" => Self::VecAxpy, "vec-mul" => Self::VecMul, "outer-add" => Self::OuterAdd,
            "mat-mul" => Self::MatMul, "mat-solve" => Self::MatSolve, "mat-ns-sqrt" => Self::MatNsSqrt,
            "==" => Self::Eq, "!=" => Self::Ne, "<" => Self::Lt, "<=" => Self::Le, ">" => Self::Gt, ">=" => Self::Ge,
            "not" => Self::Not, "len" => Self::Len, "get" => Self::Get, "set" => Self::Set, "has" => Self::Has,
            "keys" => Self::Keys, "vals" => Self::Vals, "push" => Self::Push, "concat" => Self::Concat,
            "slice" => Self::Slice, "sort-by" => Self::SortBy,
            "map" => Self::Map, "filter" => Self::Filter, "fold" => Self::Fold, "any" => Self::Any, "all" => Self::All,
            "contains" => Self::Contains, "index-of" => Self::IndexOf, "last-index-of" => Self::LastIndexOf,
            "extract-nums" => Self::ExtractNums, "eval-arith" => Self::EvalArith,
            "lower" => Self::Lower, "upper" => Self::Upper, "trim" => Self::Trim, "split" => Self::Split,
            "join" => Self::Join, "starts-with" => Self::StartsWith, "replace" => Self::Replace,
            "chars" => Self::Chars, "char-code" => Self::CharCode, "from-char-code" => Self::FromCharCode,
            "range" => Self::Range, "now-secs" => Self::NowSecs, "str" => Self::Str, "num" => Self::Num,
            "json-parse" => Self::JsonParse, "json-str" => Self::JsonStr, "sha256" => Self::Sha256,
            "intern" => Self::Intern, "word" => Self::Word, "word-id" => Self::WordId, "lexicon-stats" => Self::LexiconStats,
            "call-grid" => Self::CallGrid, "grid-data" => Self::GridData, "grid-set-data" => Self::GridSetData,
            "grid-map-get" => Self::GridMapGet, "grid-map-put" => Self::GridMapPut, "grid-map-put2" => Self::GridMapPut2,
            "grid-save" => Self::GridSave, "grid-ids" => Self::GridIds, "grid-meta" => Self::GridMeta,
            "grid-src" => Self::GridSrc, "grid-define" => Self::GridDefine, "try-grid-define" => Self::TryGridDefine, "grid-delete" => Self::GridDelete,
            "http-fetch" => Self::HttpFetch, "http-fetch-many" => Self::HttpFetchMany, "url-encode" => Self::UrlEncode,
            "blob-put" => Self::BlobPut, "blob-get" => Self::BlobGet, "blob-list" => Self::BlobList, "blob-del" => Self::BlobDel,
            "fuzzy-scan" => Self::FuzzyScan,
            "fuzzy-maxsim" => Self::FuzzyMaxsim,
            _ => return None,
        })
    }
}
#[derive(Clone, Debug)]
pub enum Expr {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Local(usize),
    Unbound(String),
    Quote(GridVal),
    Do(Vec<Expr>),
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    Cond(Vec<(Expr, Expr)>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Let { bindings: Vec<(usize, Expr)>, body: Vec<Expr> },
    Lam { arity: usize, frame_size: usize, captures: Vec<(usize, usize)>, body: Arc<Vec<Expr>> },
    Op(OpId, Vec<Expr>),
    LocalCall(String, Vec<Expr>),
}
struct Scope {
    live: Vec<(String, usize)>,
    captures: Vec<(usize, usize)>,
    next_slot: usize,
}
impl Scope {
    fn new(params: &[String]) -> Self {
        let mut live = Vec::with_capacity(params.len());
        for (i, p) in params.iter().enumerate() { live.push((p.clone(), i)); }
        Self { live, captures: Vec::new(), next_slot: params.len() }
    }
    fn alloc(&mut self, name: &str) -> usize {
        let slot = self.next_slot;
        self.next_slot += 1;
        self.live.push((name.to_string(), slot));
        slot
    }
    fn find_local(&self, name: &str) -> Option<usize> {
        self.live.iter().rev().find(|(n, _)| n == name).map(|&(_, s)| s)
    }
}
fn resolve_var(scopes: &mut [Scope], name: &str) -> Option<usize> {
    let top = scopes.len() - 1;
    if let Some(s) = scopes[top].find_local(name) { return Some(s); }
    if top == 0 { return None; }
    let parent_slot = resolve_var(&mut scopes[..top], name)?;
    if let Some(&(_, ls)) = scopes[top].captures.iter().find(|&&(ps, _)| ps == parent_slot) {
        return Some(ls);
    }
    let local_slot = scopes[top].alloc(name);
    scopes[top].captures.push((parent_slot, local_slot));
    Some(local_slot)
}
fn compile_expr(node: &Sexp, scopes: &mut Vec<Scope>) -> Result<Expr, String> {
    Ok(match node {
        Sexp::Null => Expr::Null,
        Sexp::Bool(b) => Expr::Bool(*b),
        Sexp::Int(i) => Expr::Int(*i),
        Sexp::Float(f) => Expr::Float(*f),
        Sexp::Str(s) => Expr::Str(s.clone()),
        Sexp::Sym(s) => match resolve_var(scopes, s) {
            Some(slot) => Expr::Local(slot),
            None => Expr::Unbound(s.clone()),
        },
        Sexp::List(items) => {
            if items.is_empty() { return Ok(Expr::Op(OpId::List, Vec::new())); }
            let op = match &items[0] { Sexp::Sym(s) => s.as_str(), _ => return Err("bad head in expr".into()) };
            match op {
                "quote" => Expr::Quote(match items.get(1) {
                    Some(Sexp::Str(s) | Sexp::Sym(s)) => GridVal::Str(s.clone()),
                    Some(Sexp::Int(i)) => GridVal::Int(*i),
                    Some(Sexp::Float(f)) => GridVal::Float(*f),
                    Some(Sexp::Bool(b)) => GridVal::Bool(*b),
                    _ => GridVal::Null,
                }),
                "do" => {
                    let mut es = Vec::with_capacity(items.len() - 1);
                    for it in &items[1..] { es.push(compile_expr(it, scopes)?); }
                    Expr::Do(es)
                }
                "if" => {
                    let c = compile_expr(items.get(1).ok_or("if cond")?, scopes)?;
                    let t = compile_expr(items.get(2).ok_or("if then")?, scopes)?;
                    let el = if let Some(e) = items.get(3) { Some(Box::new(compile_expr(e, scopes)?)) } else { None };
                    Expr::If(Box::new(c), Box::new(t), el)
                }
                "cond" => {
                    let mut brs = Vec::new();
                    for br in &items[1..] {
                        if let Sexp::List(p) = br {
                            if p.len() >= 2 {
                                brs.push((compile_expr(&p[0], scopes)?, compile_expr(&p[1], scopes)?));
                            }
                        }
                    }
                    Expr::Cond(brs)
                }
                "and" => {
                    let mut es = Vec::with_capacity(items.len() - 1);
                    for it in &items[1..] { es.push(compile_expr(it, scopes)?); }
                    Expr::And(es)
                }
                "or" => {
                    let mut es = Vec::with_capacity(items.len() - 1);
                    for it in &items[1..] { es.push(compile_expr(it, scopes)?); }
                    Expr::Or(es)
                }
                "let" => {
                    let top = scopes.len() - 1;
                    let saved_live = scopes[top].live.len();
                    let mut bindings = Vec::new();
                    if let Some(Sexp::List(bs)) = items.get(1) {
                        for b in bs {
                            if let Sexp::List(pair) = b {
                                if let (Some(Sexp::Sym(k)), Some(e)) = (pair.first(), pair.get(1)) {
                                    let ce = compile_expr(e, scopes)?;
                                    let top2 = scopes.len() - 1;
                                    let slot = scopes[top2].alloc(k);
                                    bindings.push((slot, ce));
                                }
                            }
                        }
                    }
                    let mut body = Vec::new();
                    for bi in &items[2..] { body.push(compile_expr(bi, scopes)?); }
                    let top3 = scopes.len() - 1;
                    scopes[top3].live.truncate(saved_live);
                    Expr::Let { bindings, body }
                }
                "lam" => {
                    let params: Vec<String> = match items.get(1) {
                        Some(Sexp::List(ps)) => ps.iter().filter_map(|p| if let Sexp::Sym(s) = p { Some(s.clone()) } else { None }).collect(),
                        _ => Vec::new(),
                    };
                    let arity = params.len();
                    scopes.push(Scope::new(&params));
                    let mut body = Vec::new();
                    for bi in &items[2..] { body.push(compile_expr(bi, scopes)?); }
                    let sc = scopes.pop().unwrap();
                    Expr::Lam { arity, frame_size: sc.next_slot, captures: sc.captures, body: Arc::new(body) }
                }
                _ => {
                    let mut args = Vec::with_capacity(items.len() - 1);
                    for it in &items[1..] { args.push(compile_expr(it, scopes)?); }
                    match OpId::from_name(op) {
                        Some(id) => Expr::Op(id, args),
                        None => Expr::LocalCall(op.to_string(), args),
                    }
                }
            }
        }
    })
}
fn compile_body(params: &[String], nodes: &[Sexp]) -> Result<(usize, Vec<Expr>), String> {
    let mut scopes = vec![Scope::new(params)];
    let mut body = Vec::with_capacity(nodes.len());
    for n in nodes { body.push(compile_expr(n, &mut scopes)?); }
    Ok((scopes[0].next_slot, body))
}
fn vec12(s: &str) -> Vec<GridVal> {
    let mut v = [0.0f64; 12];
    for (i, &b) in s.as_bytes().iter().enumerate() { v[i % 12] += ((b as f64) * 0.137 + (i as f64) * PHI).sin(); }
    let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if norm > 1e-9 { for x in &mut v { *x /= norm; } }
    v.into_iter().map(GridVal::Float).collect()
}
fn cosine(a: &[GridVal], b: &[GridVal]) -> f64 {
    let l = a.len().min(b.len());
    let (mut dot, mut na, mut nb) = (0.0, 0.0, 0.0);
    for i in 0..l { let (x, y) = (a[i].as_f64(), b[i].as_f64()); dot += x*y; na += x*x; nb += y*y; }
    if na > 1e-12 && nb > 1e-12 { dot / (na * nb).sqrt() } else { 0.0 }
}
const FZ_STOP: [&str; 40] = [
    "all", "an", "and", "are", "as", "at", "be", "but", "by", "can",
    "did", "does", "for", "from", "has", "how", "in", "into", "is", "it",
    "not", "of", "on", "or", "our", "out", "that", "the", "this", "to",
    "use", "was", "we", "what", "when", "where", "who", "why", "with", "you",
];
fn fz_toks_uniq(s: &str) -> Vec<String> {
    let low = s.to_lowercase();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for w in low.split(|c: char| matches!(c, ' ' | '.' | ',' | '?' | '!' | ':' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\'' | '/' | '-' | '_' | '=' | '+' | '$' | '\n' | '\r' | '\t')) {
        if w.chars().count() >= 2 && FZ_STOP.binary_search(&w).is_err() && seen.insert(w) {
            out.push(w.to_string());
        }
    }
    out
}
fn fz_stem(w0: &str) -> String {
    let w = w0.to_lowercase();
    let lw = w.chars().count();
    if lw < 4 { return w; }
    if lw >= 7 && (w.ends_with("tion") || w.ends_with("ment") || w.ends_with("ness") || w.ends_with("able")) {
        return w[..w.len() - 4].to_string();
    }
    if lw >= 6 && w.ends_with("ing") { return w[..w.len() - 3].to_string(); }
    if lw >= 6 && w.ends_with("ies") { return format!("{}y", &w[..w.len() - 3]); }
    if lw >= 5 && (w.ends_with("ed") || w.ends_with("er") || w.ends_with("es") || w.ends_with("ly")) {
        return w[..w.len() - 2].to_string();
    }
    if lw >= 4 && w.ends_with('s') { return w[..w.len() - 1].to_string(); }
    w
}
fn fz_trigrams(w0: &str) -> Vec<String> {
    let w = format!("^{}$", w0.to_lowercase());
    let cs: Vec<char> = w.chars().collect();
    if cs.len() < 3 { return vec![w]; }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for win in cs.windows(3) {
        let s: String = win.iter().collect();
        if seen.insert(s.clone()) { out.push(s); }
    }
    out
}
fn fz_tri_dice(a: &str, b: &str) -> f64 {
    let ta = fz_trigrams(a);
    let tb = fz_trigrams(b);
    let inter = ta.iter().filter(|x| tb.contains(x)).count();
    (2.0 * inter as f64) / ((ta.len() + tb.len()).max(1) as f64)
}
fn fz_char_sim(a: &str, b: &str) -> f64 {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    let ml = ca.len().min(cb.len());
    if ml == 0 { return 0.0; }
    let eq = (0..ml).filter(|&i| ca[i] == cb[i]).count();
    (eq as f64) / (ca.len().max(cb.len()) as f64)
}
fn fz_tok_sim(q: &str, d: &str) -> f64 {
    if q == d { return 1.0; }
    let sq = fz_stem(q);
    let sd = fz_stem(d);
    if sq.chars().count() >= 3 && sq == sd { return 0.94; }
    let lq = q.chars().count();
    let ld = d.chars().count();
    if (lq >= 4 && d.contains(q)) || (ld >= 4 && q.contains(d)) { return 0.80; }
    if (lq as isize - ld as isize).abs() > 3 { return 0.0; }
    let td = fz_tri_dice(q, d);
    let cs = fz_char_sim(q, d);
    let pf: f64 = if lq >= 4 && ld >= 4 && (lq as isize - ld as isize).abs() <= 2
        && q.chars().take(3).eq(d.chars().take(3)) && td >= 0.30 { 0.55 } else { 0.0 };
    let sc = pf.max(td.max(0.88 * cs));
    if sc >= 0.48 { sc } else { 0.0 }
}
#[derive(Clone, Debug)]
pub struct CompiledFn { pub arity: usize, pub frame_size: usize, pub body: Vec<Expr> }
#[derive(Clone, Debug)]
pub struct CompiledExpr { pub frame_size: usize, pub expr: Expr }
#[derive(Clone, Debug)]
pub struct GridCapsule {
    pub id: String, pub sphere: u8, pub conduits: Vec<String>, pub src: String, pub bytes: usize, pub sha256: String,
    pub data: BTreeMap<String, GridVal>, pub fns: BTreeMap<String, Arc<CompiledFn>>, pub tests: Vec<(String, CompiledExpr)>, pub raw_tokens: Vec<String>,
    pub compiled: bool,
}
#[derive(Clone, Debug, Default)]
pub struct GridFabric {
    pub grids: BTreeMap<String, GridCapsule>,
    pub blobs: BTreeMap<String, Arc<Vec<u8>>>,
    pub lexicon: UnifiedLexicon,
    pub word_lexicon: UnifiedLexicon,
    pub cold_path: Option<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    pub last_sig: Option<(SystemTime, u64)>,
}
#[cfg(not(target_arch = "wasm32"))]
fn file_sig(path: &Path) -> Option<(SystemTime, u64)> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok().map(|t| (t, m.len())))
}
#[derive(Clone, Debug)]
pub struct VerifyReport { pub ok: bool, pub grids: usize, pub passed: usize, pub failed: usize, pub raw_total_bytes: usize, pub max_capsule_bytes: usize, pub failures: Vec<String>, pub timings_ms: Vec<(String, u64)> }
fn parse_grid_defs(gform: &[Sexp], want_data: bool) -> Result<(Option<u8>, Vec<String>, Vec<(String, CompiledExpr)>, BTreeMap<String, Arc<CompiledFn>>, Vec<(String, CompiledExpr)>), String> {
    let (mut sp, mut conduits, mut data_exprs, mut fns, mut tests) = (None, Vec::new(), Vec::new(), BTreeMap::new(), Vec::new());
    for item in &gform[2..] {
        if let Sexp::List(p) = item {
            if let Some(Sexp::Sym(h)) = p.first() {
                match h.as_str() {
                    "sphere" => if let Some(Sexp::Int(v)) = p.get(1) { sp = Some((*v).clamp(1, 12) as u8); },
                    "conduits" => for c in &p[1..] { if let Sexp::Str(s) | Sexp::Sym(s) = c { conduits.push(s.clone()); } },
                    "data" if want_data => if let (Some(Sexp::Str(k) | Sexp::Sym(k)), Some(e)) = (p.get(1), p.get(2)) {
                        let (fs, mut body) = compile_body(&[], std::slice::from_ref(e))?;
                        data_exprs.push((k.clone(), CompiledExpr { frame_size: fs, expr: body.pop().unwrap_or(Expr::Null) }));
                    },
                    "fn" => if let (Some(Sexp::Sym(n)), Some(Sexp::List(ps))) = (p.get(1), p.get(2)) {
                        let params: Vec<String> = ps.iter().filter_map(|x| if let Sexp::Sym(s) = x { Some(s.clone()) } else { None }).collect();
                        let (arity, (frame_size, body)) = (params.len(), compile_body(&params, &p[3..])?);
                        fns.insert(n.clone(), Arc::new(CompiledFn { arity, frame_size, body }));
                    },
                    "test" => if let (Some(Sexp::Str(tn) | Sexp::Sym(tn)), Some(e)) = (p.get(1), p.get(2)) {
                        let (fs, mut body) = compile_body(&[], std::slice::from_ref(e))?;
                        tests.push((tn.clone(), CompiledExpr { frame_size: fs, expr: body.pop().unwrap_or(Expr::Null) }));
                    },
                    _ => {}
                }
            }
        }
    }
    Ok((sp, conduits, data_exprs, fns, tests))
}
impl GridFabric {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_dir(&mut self, dir: &Path) -> Result<usize, String> {
        let mut files: Vec<PathBuf> = fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("k12g")).collect();
        files.sort();
        for f in &files {
            let src = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
            self.register_source_opts(&src, None, None, true)?;
        }
        Ok(files.len())
    }
    pub fn ensure_compiled(&mut self, gid: &str) -> Result<(), String> {
        if self.grids.get(gid).map(|g| g.compiled).unwrap_or(true) { return Ok(()); }
        let src = self.grids.get(gid).map(|g| g.src.clone()).unwrap_or_default();
        let forms = parse_sexp(&src)?;
        let Some(Sexp::List(gform)) = forms.first() else { return Err(format!("expected (grid ...) in {gid}")); };
        let (_, conduits, _, fns, tests) = parse_grid_defs(gform, false)?;
        if let Some(g) = self.grids.get_mut(gid) { g.conduits = conduits; g.fns = fns; g.tests = tests; g.compiled = true; }
        Ok(())
    }
    pub fn register_source_opts(&mut self, src: &str, forced_id: Option<&str>, forced_sphere: Option<u8>, eval_data: bool) -> Result<String, String> {
        let raw_bytes = src.len();
        if raw_bytes > GRID_MAX_BYTES { return Err(format!("exceeds 12KB: {raw_bytes} > {GRID_MAX_BYTES}")); }
        let forms = parse_sexp(src)?;
        let gform = match forms.first() {
            Some(Sexp::List(l)) if matches!(l.first(), Some(Sexp::Sym(s)) if s == "grid") => l,
            _ => return Err("expected (grid ...)".into()),
        };
        let id = match forced_id {
            Some(s) => s.to_string(),
            None => match gform.get(1) { Some(Sexp::Str(s) | Sexp::Sym(s)) => s.clone(), _ => return Err("missing id".into()) },
        };
        let (sp_opt, conduits, data_exprs, fns, tests) = parse_grid_defs(gform, true)?;
        let sphere = sp_opt.or(forced_sphere).unwrap_or(1);
        let raw_tokens = tokenize_lossless(src);
        for t in &raw_tokens { self.lexicon.intern(t); }
        let capsule = GridCapsule {
            id: id.clone(), sphere, conduits, src: src.to_string(), bytes: raw_bytes, sha256: sha256_hex(src),
            data: BTreeMap::new(), fns, tests, raw_tokens, compiled: true,
        };
        let prev = self.grids.insert(id.clone(), capsule);
        if eval_data {
            for (k, ce) in data_exprs {
                let mut frame = vec![GridVal::Null; ce.frame_size];
                match self.eval_expr(&ce.expr, &mut frame, &id, 0) {
                    Ok(v) => {
                        self.index_words(&v);
                        if let Some(g) = self.grids.get_mut(&id) { g.data.insert(k, v); }
                    }
                    Err(err) => {
                        if let Some(p) = prev { self.grids.insert(id, p); } else { self.grids.remove(&id); }
                        return Err(err);
                    }
                }
            }
        }
        Ok(id)
    }
    fn index_words(&mut self, v: &GridVal) {
        match v {
            GridVal::Str(s) => {
                let mut cur = String::new();
                for ch in s.to_ascii_lowercase().chars() {
                    if ch.is_ascii_alphanumeric() || ch == '_' { cur.push(ch); }
                    else if !cur.is_empty() { self.word_lexicon.intern(&cur); cur.clear(); }
                }
                if !cur.is_empty() { self.word_lexicon.intern(&cur); }
            }
            GridVal::List(xs) => for x in xs.iter() { self.index_words(x); },
            GridVal::Map(m) => for (k, val) in m.iter() { self.word_lexicon.intern(k); self.index_words(val); },
            _ => {}
        }
    }
    pub fn call_grid(&mut self, gid: &str, fname: &str, args: &[GridVal]) -> Result<GridVal, String> {
        self.call_depth(gid, fname, args, 0)
    }
    fn call_depth(&mut self, gid: &str, fname: &str, args: &[GridVal], depth: usize) -> Result<GridVal, String> {
        if depth > 2048 { return Err("max recursion".into()); }
        self.ensure_compiled(gid)?;
        let gfn = self.grids.get(gid).and_then(|g| g.fns.get(fname)).cloned()
            .ok_or_else(|| format!("fn '{fname}' not found in '{gid}'"))?;
        let mut frame = vec![GridVal::Null; gfn.frame_size.max(gfn.arity)];
        for i in 0..gfn.arity {
            if let Some(v) = args.get(i) { frame[i] = v.clone(); }
        }
        let mut res = GridVal::Null;
        for expr in &gfn.body { res = self.eval_expr(expr, &mut frame, gid, depth + 1)?; }
        Ok(res)
    }
    fn run_cl(&mut self, body: &[Expr], frame: &mut [GridVal], gid: &str, depth: usize) -> Result<GridVal, String> {
        let mut r = GridVal::Null;
        for e in body { r = self.eval_expr(e, frame, gid, depth + 1)?; }
        Ok(r)
    }
    fn cl_frame(cl: &GridVal) -> Result<(usize, Vec<GridVal>, Arc<Vec<Expr>>, String), String> {
        if let GridVal::Closure(cv) = cl {
            let mut f = vec![GridVal::Null; cv.frame_size.max(cv.arity)];
            for (s, v) in &cv.captured { if *s < f.len() { f[*s] = v.clone(); } }
            Ok((cv.arity, f, Arc::clone(&cv.body), cv.grid_id.clone()))
        } else { Err("expected closure".into()) }
    }
    fn call_closure(&mut self, cl: &GridVal, args: &[GridVal], depth: usize) -> Result<GridVal, String> {
        let (arity, mut f, body, gid) = Self::cl_frame(cl)?;
        for i in 0..arity { if let Some(v) = args.get(i) { f[i] = v.clone(); } }
        self.run_cl(&body, &mut f, &gid, depth)
    }
    fn eval_expr(&mut self, expr: &Expr, slots: &mut [GridVal], cur: &str, depth: usize) -> Result<GridVal, String> {
        if depth > 2048 { return Err("max recursion".into()); }
        match expr {
            Expr::Null => Ok(GridVal::Null),
            Expr::Bool(b) => Ok(GridVal::Bool(*b)),
            Expr::Int(i) => Ok(GridVal::Int(*i)),
            Expr::Float(f) => Ok(GridVal::Float(*f)),
            Expr::Str(s) => Ok(GridVal::Str(s.clone())),
            Expr::Local(i) => Ok(slots.get(*i).cloned().unwrap_or(GridVal::Null)),
            Expr::Unbound(s) => Err(format!("unbound '{s}' in {cur}")),
            Expr::Quote(v) => Ok(v.clone()),
            Expr::Do(xs) => {
                let mut r = GridVal::Null;
                for it in xs { r = self.eval_expr(it, slots, cur, depth + 1)?; }
                Ok(r)
            }
            Expr::If(c, t, el) => {
                if self.eval_expr(c, slots, cur, depth + 1)?.as_bool() {
                    self.eval_expr(t, slots, cur, depth + 1)
                } else if let Some(e) = el {
                    self.eval_expr(e, slots, cur, depth + 1)
                } else { Ok(GridVal::Null) }
            }
            Expr::Cond(brs) => {
                for (c, b) in brs {
                    if self.eval_expr(c, slots, cur, depth + 1)?.as_bool() {
                        return self.eval_expr(b, slots, cur, depth + 1);
                    }
                }
                Ok(GridVal::Null)
            }
            Expr::And(xs) => {
                for it in xs { if !self.eval_expr(it, slots, cur, depth + 1)?.as_bool() { return Ok(GridVal::Bool(false)); } }
                Ok(GridVal::Bool(true))
            }
            Expr::Or(xs) => {
                for it in xs {
                    let v = self.eval_expr(it, slots, cur, depth + 1)?;
                    if v.as_bool() { return Ok(v); }
                }
                Ok(GridVal::Bool(false))
            }
            Expr::Let { bindings, body } => {
                for (slot, e) in bindings {
                    let v = self.eval_expr(e, slots, cur, depth + 1)?;
                    slots[*slot] = v;
                }
                let mut r = GridVal::Null;
                for bi in body { r = self.eval_expr(bi, slots, cur, depth + 1)?; }
                Ok(r)
            }
            Expr::Lam { arity, frame_size, captures, body } => {
                let mut captured = Vec::with_capacity(captures.len());
                for &(ps, ls) in captures {
                    captured.push((ls, slots.get(ps).cloned().unwrap_or(GridVal::Null)));
                }
                Ok(GridVal::Closure(Arc::new(ClosureVal { arity: *arity, frame_size: *frame_size, captured, body: body.clone(), grid_id: cur.to_string() })))
            }
            Expr::Op(op, ae) => match (op, ae.as_slice()) {
                (OpId::Not, [x]) => Ok(GridVal::Bool(!self.eval_expr(x, slots, cur, depth + 1)?.as_bool())),
                (OpId::Len, [x]) => Ok(GridVal::Int(match self.eval_expr(x, slots, cur, depth + 1)? { GridVal::Str(s) => s.len() as i64, GridVal::List(l) => l.len() as i64, GridVal::Map(m) => m.len() as i64, _ => 0 })),
                (OpId::Add | OpId::Sub | OpId::Mul, [x, y]) => { let (a, b) = (self.eval_expr(x, slots, cur, depth + 1)?, self.eval_expr(y, slots, cur, depth + 1)?); Ok(match (op, a, b) { (OpId::Add, GridVal::Int(i), GridVal::Int(j)) => GridVal::Int(i + j), (OpId::Sub, GridVal::Int(i), GridVal::Int(j)) => GridVal::Int(i - j), (OpId::Mul, GridVal::Int(i), GridVal::Int(j)) => GridVal::Int(i * j), (OpId::Add, a, b) => GridVal::Float(a.as_f64() + b.as_f64()), (OpId::Sub, a, b) => GridVal::Float(a.as_f64() - b.as_f64()), (_, a, b) => GridVal::Float(a.as_f64() * b.as_f64()) }) }
                (OpId::Eq | OpId::Ne, [x, y]) => { let (a, b) = (self.eval_expr(x, slots, cur, depth + 1)?, self.eval_expr(y, slots, cur, depth + 1)?); Ok(GridVal::Bool(if matches!(op, OpId::Eq) { a.deep_eq(&b) } else { !a.deep_eq(&b) })) }
                (OpId::Lt | OpId::Le | OpId::Gt | OpId::Ge, [x, y]) => { let (a, b) = (self.eval_expr(x, slots, cur, depth + 1)?.as_f64(), self.eval_expr(y, slots, cur, depth + 1)?.as_f64()); Ok(GridVal::Bool(match op { OpId::Lt => a < b, OpId::Le => a <= b, OpId::Gt => a > b, _ => a >= b })) }
                (OpId::Get, [x, y]) => { let (c, k) = (self.eval_expr(x, slots, cur, depth + 1)?, self.eval_expr(y, slots, cur, depth + 1)?); Ok(match (c, k) { (GridVal::List(xs), GridVal::Int(i)) => if i >= 0 { xs.get(i as usize).cloned().unwrap_or(GridVal::Null) } else { GridVal::Null }, (GridVal::Map(m), GridVal::Str(s)) => m.get(&s).cloned().unwrap_or(GridVal::Null), (GridVal::Map(m), kv) => m.get(&kv.as_str_owned()).cloned().unwrap_or(GridVal::Null), _ => GridVal::Null }) }
                (OpId::Has, [x, y]) => { let (c, k) = (self.eval_expr(x, slots, cur, depth + 1)?, self.eval_expr(y, slots, cur, depth + 1)?); Ok(GridVal::Bool(match c { GridVal::Map(m) => match k { GridVal::Str(s) => m.contains_key(&s), kv => m.contains_key(&kv.as_str_owned()) }, _ => false })) }
                (OpId::Push, [x, y]) => { let (c, it) = (self.eval_expr(x, slots, cur, depth + 1)?, self.eval_expr(y, slots, cur, depth + 1)?); Ok(match c { GridVal::List(mut xs) => { Arc::make_mut(&mut xs).push(it); GridVal::List(xs) }, _ => GridVal::list(vec![it]) }) }
                (OpId::Set, [x, y, z]) => { let (c, k, v) = (self.eval_expr(x, slots, cur, depth + 1)?, self.eval_expr(y, slots, cur, depth + 1)?, self.eval_expr(z, slots, cur, depth + 1)?); Ok(match c { GridVal::List(mut xs) => { let i = k.as_i64() as usize; let r = Arc::make_mut(&mut xs); if i < r.len() { r[i] = v; } GridVal::List(xs) }, GridVal::Map(mut m) => { Arc::make_mut(&mut m).insert(k.as_str_owned(), v); GridVal::Map(m) }, o => o }) }
                _ => {
                    let mut args = Vec::with_capacity(ae.len());
                    for it in ae { args.push(self.eval_expr(it, slots, cur, depth + 1)?); }
                    if matches!(op, OpId::HttpFetch | OpId::HttpFetchMany) && cur != "BR12_NET_B" && self.grids.contains_key("BR12_NET_B") {
                        let mut m = BTreeMap::new();
                        m.insert("ok".into(), GridVal::Bool(false));
                        m.insert("caller".into(), GridVal::Str(cur.to_string()));
                        m.insert("error".into(), GridVal::Str("egress_denied_use_BR12_NET_B".into()));
                        return Ok(if matches!(op, OpId::HttpFetch) { GridVal::map(m) } else { GridVal::list(vec![GridVal::map(m)]) });
                    }
                    self.apply_op(*op, args, depth + 1)
                }
            },
            Expr::LocalCall(name, arg_exprs) => {
                let mut args = Vec::with_capacity(arg_exprs.len());
                for it in arg_exprs { args.push(self.eval_expr(it, slots, cur, depth + 1)?); }
                self.ensure_compiled(cur)?;
                if self.grids.get(cur).map(|gr| gr.fns.contains_key(name)).unwrap_or(false) {
                    self.call_depth(cur, name, &args, depth + 1)
                } else {
                    Err(format!("unknown op '{name}' in '{cur}'"))
                }
            }
        }
    }
    pub fn apply_op(&mut self, op: OpId, mut a: Vec<GridVal>, depth: usize) -> Result<GridVal, String> {
        #[inline] fn r(a: &[GridVal], i: usize) -> &GridVal { a.get(i).unwrap_or(&GridVal::Null) }
        match op {
            OpId::List => Ok(GridVal::list(a)),
            OpId::MapOf => {
                let mut m = BTreeMap::new();
                let mut it = a.into_iter();
                while let (Some(k), Some(v)) = (it.next(), it.next()) { m.insert(k.as_str_owned(), v); }
                Ok(GridVal::map(m))
            }
            OpId::Add => if a.iter().all(|v| matches!(v, GridVal::Int(_))) { Ok(GridVal::Int(a.iter().map(|v| v.as_i64()).sum())) } else { Ok(GridVal::Float(a.iter().map(|v| v.as_f64()).sum())) },
            OpId::Sub => if a.len() == 1 { match &a[0] { GridVal::Int(i) => Ok(GridVal::Int(-i)), o => Ok(GridVal::Float(-o.as_f64())) } }
                else if matches!((a.first(), a.get(1)), (Some(GridVal::Int(_)), Some(GridVal::Int(_)))) { Ok(GridVal::Int(a[0].as_i64() - a[1].as_i64())) }
                else { Ok(GridVal::Float(r(&a, 0).as_f64() - r(&a, 1).as_f64())) },
            OpId::Mul => if a.iter().all(|v| matches!(v, GridVal::Int(_))) { Ok(GridVal::Int(a.iter().map(|v| v.as_i64()).product())) } else { Ok(GridVal::Float(a.iter().map(|v| v.as_f64()).product())) },
            OpId::Div => { let d = r(&a, 1).as_f64(); Ok(GridVal::Float(if d.abs() < 1e-18 { 0.0 } else { r(&a, 0).as_f64() / d })) }
            OpId::Rem => { let d = r(&a, 1).as_i64(); Ok(GridVal::Int(if d == 0 { 0 } else { r(&a, 0).as_i64().rem_euclid(d) })) }
            OpId::Pow => Ok(GridVal::Float(r(&a, 0).as_f64().powf(r(&a, 1).as_f64()))),
            OpId::Sqrt => Ok(GridVal::Float(r(&a, 0).as_f64().max(0.0).sqrt())),
            OpId::Abs => match r(&a, 0) { GridVal::Int(i) => Ok(GridVal::Int(i.abs())), o => Ok(GridVal::Float(o.as_f64().abs())) },
            OpId::Min => Ok(if r(&a, 0).as_f64() <= r(&a, 1).as_f64() { r(&a, 0).clone() } else { r(&a, 1).clone() }),
            OpId::Max => Ok(if r(&a, 0).as_f64() >= r(&a, 1).as_f64() { r(&a, 0).clone() } else { r(&a, 1).clone() }),
            OpId::Clamp => {
                let c = r(&a, 0).as_f64().max(r(&a, 1).as_f64()).min(r(&a, 2).as_f64());
                Ok(if (c - c.round()).abs() < 1e-12 { GridVal::Int(c.round() as i64) } else { GridVal::Float(c) })
            }
            OpId::Floor => Ok(GridVal::Int(r(&a, 0).as_f64().floor() as i64)),
            OpId::Round => Ok(GridVal::Int(r(&a, 0).as_f64().round() as i64)),
            OpId::Sin => Ok(GridVal::Float(r(&a, 0).as_f64().sin())),
            OpId::Cos => Ok(GridVal::Float(r(&a, 0).as_f64().cos())),
            OpId::Exp => Ok(GridVal::Float(r(&a, 0).as_f64().clamp(-80.0, 80.0).exp())),
            OpId::Log => Ok(GridVal::Float(r(&a, 0).as_f64().max(1e-12).ln())),
            OpId::Tanh => Ok(GridVal::Float(r(&a, 0).as_f64().tanh())),
            OpId::PhiFold => Ok(GridVal::Float(r(&a, 0).as_f64() / PHI + r(&a, 1).as_f64() * (1.0 - 1.0 / PHI))),
            OpId::Vec12 => Ok(GridVal::list(vec12(&r(&a, 0).as_str_owned()))),
            OpId::Cosine => {
                let x = match a.first() { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let y = match a.get(1) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                Ok(GridVal::Float(cosine(x, y)))
            }
            OpId::Dot => {
                let x = match a.first() { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let y = match a.get(1) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let n = x.len().min(y.len());
                let mut sum = 0.0;
                for i in 0..n { sum += x[i].as_f64() * y[i].as_f64(); }
                Ok(GridVal::Float(sum))
            }
            OpId::Matvec => {
                let m = match a.first() { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let x = match a.get(1) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let mut out = Vec::with_capacity(m.len());
                for row_v in m {
                    let row = match row_v { GridVal::List(r) => r.as_slice(), _ => &[] };
                    let n = row.len().min(x.len());
                    let mut sum = 0.0;
                    for j in 0..n { sum += row[j].as_f64() * x[j].as_f64(); }
                    out.push(GridVal::Float(sum));
                }
                Ok(GridVal::list(out))
            }
            OpId::MatvecT => {
                let m = match a.first() { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let v = match a.get(1) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let cols = m.first().and_then(|r| if let GridVal::List(xs) = r { Some(xs.len()) } else { None }).unwrap_or(0);
                let mut out = vec![0.0f64; cols];
                for (i, row_v) in m.iter().enumerate() {
                    let vi = v.get(i).map(|x| x.as_f64()).unwrap_or(0.0);
                    if let GridVal::List(row) = row_v {
                        for (j, cell) in row.iter().enumerate() {
                            if j < cols { out[j] += cell.as_f64() * vi; }
                        }
                    }
                }
                Ok(GridVal::list(out.into_iter().map(GridVal::Float).collect()))
            }
            OpId::VecAxpy => {
                let alpha = r(&a, 0).as_f64();
                let y = match a.get(1) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let beta = r(&a, 2).as_f64();
                let x = match a.get(3) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let n = y.len().max(x.len());
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    let yi = y.get(i).map(|v| v.as_f64()).unwrap_or(0.0);
                    let xi = x.get(i).map(|v| v.as_f64()).unwrap_or(0.0);
                    out.push(GridVal::Float(alpha * yi + beta * xi));
                }
                Ok(GridVal::list(out))
            }
            OpId::VecMul => {
                let x = match a.first() { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let y = match a.get(1) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let n = x.len().min(y.len());
                let mut out = Vec::with_capacity(n);
                for i in 0..n { out.push(GridVal::Float(x[i].as_f64() * y[i].as_f64())); }
                Ok(GridVal::list(out))
            }
            OpId::OuterAdd => {
                let m = match a.first() { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let decay = r(&a, 1).as_f64();
                let lr = r(&a, 2).as_f64();
                let u = match a.get(3) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let v = match a.get(4) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let mut out = Vec::with_capacity(m.len());
                for (i, row_v) in m.iter().enumerate() {
                    let row = match row_v { GridVal::List(r) => r.as_slice(), _ => &[] };
                    let ui = u.get(i).map(|val| val.as_f64()).unwrap_or(0.0);
                    let mut nrow = Vec::with_capacity(row.len());
                    for (j, cell) in row.iter().enumerate() {
                        let vj = v.get(j).map(|val| val.as_f64()).unwrap_or(0.0);
                        nrow.push(GridVal::Float(decay * cell.as_f64() + lr * ui * vj));
                    }
                    out.push(GridVal::list(nrow));
                }
                Ok(GridVal::list(out))
            }
            OpId::MatMul => {
                let to_mat = |val: &GridVal| -> Vec<Vec<f64>> {
                    match val {
                        GridVal::List(rows) => rows.iter().take(256).map(|rv| match rv {
                            GridVal::List(cs) => cs.iter().take(256).map(|c| c.as_f64()).collect(),
                            _ => vec![],
                        }).collect(),
                        _ => vec![],
                    }
                };
                let ma = to_mat(r(&a, 0));
                let mb = to_mat(r(&a, 1));
                let m = ma.len();
                let k = ma.first().map(|x| x.len()).unwrap_or(0).min(mb.len());
                let n = mb.first().map(|x| x.len()).unwrap_or(0);
                if m == 0 || k == 0 || n == 0 {
                    return Ok(GridVal::list(vec![]));
                }
                let mut out = Vec::with_capacity(m);
                for i in 0..m {
                    let mut row = vec![0.0f64; n];
                    for p in 0..k {
                        let aip = ma[i].get(p).copied().unwrap_or(0.0);
                        if aip == 0.0 { continue; }
                        let brow = &mb[p];
                        for j in 0..n {
                            row[j] += aip * brow.get(j).copied().unwrap_or(0.0);
                        }
                    }
                    out.push(GridVal::list(row.into_iter().map(|v| GridVal::Float(if v.is_finite() { v } else { 0.0 })).collect()));
                }
                Ok(GridVal::list(out))
            }
            OpId::MatSolve => {
                let ma_rows = match r(&a, 0) { GridVal::List(rs) => rs.as_slice(), _ => &[] };
                let n = ma_rows.len().min(256);
                if n == 0 { return Ok(GridVal::list(vec![])); }
                let mut mat_a = vec![vec![0.0f64; n]; n];
                for i in 0..n {
                    if let GridVal::List(cs) = &ma_rows[i] {
                        for j in 0..n.min(cs.len()) { mat_a[i][j] = cs[j].as_f64(); }
                    }
                }
                let (b_is_1d, rhs_cols, mut mat_b) = match a.get(1) {
                    None | Some(GridVal::Null) => {
                        let mut id = vec![vec![0.0f64; n]; n];
                        for i in 0..n { id[i][i] = 1.0; }
                        (false, n, id)
                    }
                    Some(GridVal::List(bs)) if bs.first().map(|v| matches!(v, GridVal::List(_))).unwrap_or(false) => {
                        let m = bs.first().and_then(|v| if let GridVal::List(cs) = v { Some(cs.len()) } else { None }).unwrap_or(0).min(256);
                        let mut mb = vec![vec![0.0f64; m]; n];
                        for i in 0..n.min(bs.len()) {
                            if let GridVal::List(cs) = &bs[i] {
                                for j in 0..m.min(cs.len()) { mb[i][j] = cs[j].as_f64(); }
                            }
                        }
                        (false, m, mb)
                    }
                    Some(GridVal::List(bs)) => {
                        let mut mb = vec![vec![0.0f64; 1]; n];
                        for i in 0..n.min(bs.len()) { mb[i][0] = bs[i].as_f64(); }
                        (true, 1, mb)
                    }
                    _ => return Err("mat-solve expects RHS list/matrix or null".into()),
                };
                if rhs_cols == 0 { return Ok(GridVal::list(vec![])); }
                for col in 0..n {
                    let mut piv = col;
                    let mut best = mat_a[col][col].abs();
                    for row in (col + 1)..n { let v = mat_a[row][col].abs(); if v > best { best = v; piv = row; } }
                    if piv != col { mat_a.swap(col, piv); mat_b.swap(col, piv); }
                    let diag = if mat_a[col][col].abs() < 1e-12 { if mat_a[col][col] < 0.0 { -1e-12 } else { 1e-12 } } else { mat_a[col][col] };
                    for j in col..n { mat_a[col][j] /= diag; }
                    for j in 0..rhs_cols { mat_b[col][j] /= diag; }
                    for row in 0..n {
                        if row == col { continue; }
                        let f = mat_a[row][col]; if f == 0.0 { continue; }
                        for j in col..n { mat_a[row][j] -= f * mat_a[col][j]; }
                        for j in 0..rhs_cols { mat_b[row][j] -= f * mat_b[col][j]; }
                    }
                }
                let fz = |v: f64| GridVal::Float(if v.is_finite() { v } else { 0.0 });
                if b_is_1d { Ok(GridVal::list(mat_b.into_iter().map(|r| fz(r[0])).collect())) }
                else { Ok(GridVal::list(mat_b.into_iter().map(|r| GridVal::list(r.into_iter().map(fz).collect())).collect())) }
            }
            OpId::MatNsSqrt => {
                let c_rows = match r(&a, 0) { GridVal::List(rs) => rs.as_slice(), _ => &[] };
                let n = c_rows.len().min(256);
                if n == 0 { return Ok(GridVal::list(vec![])); }
                let steps = a.get(1).map(|v| v.as_i64()).unwrap_or(8).clamp(1, 12) as usize;
                let (mut fnorm2, mut y, mut z) = (0.0f64, vec![vec![0.0f64; n]; n], vec![vec![0.0f64; n]; n]);
                for i in 0..n {
                    z[i][i] = 1.0;
                    if let GridVal::List(cs) = &c_rows[i] { for j in 0..n.min(cs.len()) { let v = cs[j].as_f64(); y[i][j] = v; fnorm2 += v * v; } }
                }
                let alpha = fnorm2.sqrt().max(1e-9);
                for i in 0..n { for j in 0..n { y[i][j] /= alpha; } }
                let mm = |p: &[Vec<f64>], q: &[Vec<f64>]| -> Vec<Vec<f64>> {
                    let mut out = vec![vec![0.0f64; n]; n];
                    for i in 0..n { for k in 0..n { let pik = p[i][k]; if pik != 0.0 { for j in 0..n { out[i][j] += pik * q[k][j]; } } } }
                    out
                };
                for _ in 0..steps {
                    let zy = mm(&z, &y);
                    let mut t = vec![vec![0.0f64; n]; n];
                    for i in 0..n { for j in 0..n { t[i][j] = 0.5 * ((if i == j { 3.0 } else { 0.0 }) - zy[i][j]); } }
                    let (ny, nz) = (mm(&y, &t), mm(&t, &z));
                    y = ny; z = nz;
                }
                let sc = alpha.sqrt();
                Ok(GridVal::list(y.into_iter().map(|r| GridVal::list(r.into_iter().map(|v| { let s = v * sc; GridVal::Float(if s.is_finite() { s } else { 0.0 }) }).collect())).collect()))
            }
            OpId::Eq => Ok(GridVal::Bool(r(&a, 0).deep_eq(r(&a, 1)))),
            OpId::Ne => Ok(GridVal::Bool(!r(&a, 0).deep_eq(r(&a, 1)))),
            OpId::Lt => Ok(GridVal::Bool(r(&a, 0).as_f64() < r(&a, 1).as_f64())),
            OpId::Le => Ok(GridVal::Bool(r(&a, 0).as_f64() <= r(&a, 1).as_f64())),
            OpId::Gt => Ok(GridVal::Bool(r(&a, 0).as_f64() > r(&a, 1).as_f64())),
            OpId::Ge => Ok(GridVal::Bool(r(&a, 0).as_f64() >= r(&a, 1).as_f64())),
            OpId::Not => Ok(GridVal::Bool(!r(&a, 0).as_bool())),
            OpId::Len => Ok(GridVal::Int(match r(&a, 0) { GridVal::Str(s) => s.len() as i64, GridVal::List(l) => l.len() as i64, GridVal::Map(m) => m.len() as i64, _ => 0 })),
            OpId::Get => match (r(&a, 0), r(&a, 1)) {
                (GridVal::List(xs), GridVal::Int(i)) => Ok(if *i >= 0 { xs.get(*i as usize).cloned().unwrap_or(GridVal::Null) } else { GridVal::Null }),
                (GridVal::Map(m), GridVal::Str(k)) => Ok(m.get(k).cloned().unwrap_or(GridVal::Null)),
                (GridVal::Map(m), k) => Ok(m.get(&k.as_str_owned()).cloned().unwrap_or(GridVal::Null)),
                _ => Ok(GridVal::Null),
            },
            OpId::Set => {
                if a.is_empty() { return Ok(GridVal::Null); }
                let val = if a.len() > 2 { a.swap_remove(2) } else { GridVal::Null };
                let key = if a.len() > 1 { a.swap_remove(1) } else { GridVal::Null };
                match a.swap_remove(0) {
                    GridVal::List(mut xs) => { let i = key.as_i64() as usize; let v = Arc::make_mut(&mut xs); if i < v.len() { v[i] = val; } Ok(GridVal::List(xs)) }
                    GridVal::Map(mut m) => { Arc::make_mut(&mut m).insert(key.as_str_owned(), val); Ok(GridVal::Map(m)) }
                    o => Ok(o),
                }
            }
            OpId::Has => match r(&a, 0) {
                GridVal::Map(m) => Ok(GridVal::Bool(match r(&a, 1) { GridVal::Str(k) => m.contains_key(k), k => m.contains_key(&k.as_str_owned()) })),
                _ => Ok(GridVal::Bool(false)),
            },
            OpId::Keys => match r(&a, 0) { GridVal::Map(m) => Ok(GridVal::list(m.keys().cloned().map(GridVal::Str).collect())), _ => Ok(GridVal::list(Vec::new())) },
            OpId::Vals => match r(&a, 0) { GridVal::Map(m) => Ok(GridVal::list(m.values().cloned().collect())), _ => Ok(GridVal::list(Vec::new())) },
            OpId::Push => {
                let item = if a.len() > 1 { a.swap_remove(1) } else { GridVal::Null };
                if a.is_empty() { return Ok(GridVal::list(vec![item])); }
                match a.swap_remove(0) {
                    GridVal::List(mut xs) => { Arc::make_mut(&mut xs).push(item); Ok(GridVal::List(xs)) }
                    _ => Ok(GridVal::list(vec![item])),
                }
            }
            OpId::Concat => if !a.is_empty() && a.iter().all(|v| matches!(v, GridVal::List(_))) {
                let cap: usize = a.iter().map(|v| if let GridVal::List(xs) = v { xs.len() } else { 0 }).sum();
                let mut out = Vec::with_capacity(cap);
                for v in a { if let GridVal::List(xs) = v { out.extend(xs.iter().cloned()); } }
                Ok(GridVal::list(out))
            } else {
                let mut s = String::new();
                for v in &a {
                    if let GridVal::Str(st) = v { s.push_str(st); } else { s.push_str(&v.as_str_owned()); }
                }
                Ok(GridVal::Str(s))
            },
            OpId::Slice => {
                let s = r(&a, 1).as_i64().max(0) as usize;
                let e_opt = a.get(2).map(|v| v.as_i64().max(0) as usize);
                match r(&a, 0) {
                    GridVal::List(xs) => { let e = e_opt.unwrap_or(xs.len()).min(xs.len()); Ok(GridVal::list(xs[s.min(e)..e].to_vec())) }
                    GridVal::Str(st) => {
                        if st.is_ascii() { let e = e_opt.unwrap_or(st.len()).min(st.len()); Ok(GridVal::Str(st[s.min(e)..e].to_string())) }
                        else { let cs: Vec<char> = st.chars().collect(); let e = e_opt.unwrap_or(cs.len()).min(cs.len()); Ok(GridVal::Str(cs[s.min(e)..e].iter().collect())) }
                    }
                    o => Ok(o.clone()),
                }
            }
            OpId::SortBy => {
                let mut xs = match r(&a, 0) { GridVal::List(l) => (**l).clone(), _ => Vec::new() };
                let k_arg = r(&a, 1).clone();
                let desc = r(&a, 2).as_bool();
                if matches!(k_arg, GridVal::Closure(_)) {
                    let mut keyed: Vec<(f64, String, GridVal)> = Vec::with_capacity(xs.len());
                    for x in xs {
                        let kv = self.call_closure(&k_arg, std::slice::from_ref(&x), depth)?;
                        let (kf, ks) = match &kv {
                            GridVal::Str(s) => (0.0, s.clone()),
                            _ => (kv.as_f64(), String::new()),
                        };
                        keyed.push((kf, ks, x));
                    }
                    keyed.sort_by(|a, b| {
                        let o = if !a.1.is_empty() || !b.1.is_empty() { a.1.cmp(&b.1) }
                                else { a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal) };
                        if desc { o.reverse() } else { o }
                    });
                    return Ok(GridVal::list(keyed.into_iter().map(|t| t.2).collect()));
                }
                let key = k_arg.as_str_owned();
                xs.sort_by(|x, y| {
                    let vx = match x {
                        GridVal::Map(m) if !key.is_empty() => m.get(&key).map(|v| v.as_f64()).unwrap_or(0.0),
                        _ => x.as_f64(),
                    };
                    let vy = match y {
                        GridVal::Map(m) if !key.is_empty() => m.get(&key).map(|v| v.as_f64()).unwrap_or(0.0),
                        _ => y.as_f64(),
                    };
                    let o = vx.partial_cmp(&vy).unwrap_or(std::cmp::Ordering::Equal);
                    if desc { o.reverse() } else { o }
                });
                Ok(GridVal::list(xs))
            }
            OpId::Map => {
                let xs = match r(&a, 0) { GridVal::List(l) => Arc::clone(l), _ => Arc::new(Vec::new()) };
                let (arity, mut f, body, gid) = Self::cl_frame(r(&a, 1))?;
                let mut out = Vec::with_capacity(xs.len());
                for x in xs.iter() { if arity > 0 { f[0] = x.clone(); } out.push(self.run_cl(&body, &mut f, &gid, depth)?); }
                Ok(GridVal::list(out))
            }
            OpId::Filter => {
                let xs = match r(&a, 0) { GridVal::List(l) => Arc::clone(l), _ => Arc::new(Vec::new()) };
                let (arity, mut f, body, gid) = Self::cl_frame(r(&a, 1))?;
                let mut out = Vec::new();
                for x in xs.iter() { if arity > 0 { f[0] = x.clone(); } if self.run_cl(&body, &mut f, &gid, depth)?.as_bool() { out.push(x.clone()); } }
                Ok(GridVal::list(out))
            }
            OpId::Fold => {
                let xs = match r(&a, 0) { GridVal::List(l) => Arc::clone(l), _ => Arc::new(Vec::new()) };
                let cl = r(&a, 2).clone();
                let mut acc = if a.len() > 1 { std::mem::replace(&mut a[1], GridVal::Null) } else { GridVal::Null };
                let (arity, mut f, body, gid) = Self::cl_frame(&cl)?;
                for x in xs.iter() {
                    if arity > 0 { f[0] = acc; }
                    if arity > 1 { f[1] = x.clone(); }
                    acc = self.run_cl(&body, &mut f, &gid, depth)?;
                    if arity > 0 { f[0] = GridVal::Null; }
                }
                Ok(acc)
            }
            OpId::Any => {
                let xs = match r(&a, 0) { GridVal::List(l) => Arc::clone(l), _ => Arc::new(Vec::new()) };
                let (arity, mut f, body, gid) = Self::cl_frame(r(&a, 1))?;
                for x in xs.iter() { if arity > 0 { f[0] = x.clone(); } if self.run_cl(&body, &mut f, &gid, depth)?.as_bool() { return Ok(GridVal::Bool(true)); } }
                Ok(GridVal::Bool(false))
            }
            OpId::All => {
                let xs = match r(&a, 0) { GridVal::List(l) => Arc::clone(l), _ => Arc::new(Vec::new()) };
                let (arity, mut f, body, gid) = Self::cl_frame(r(&a, 1))?;
                for x in xs.iter() { if arity > 0 { f[0] = x.clone(); } if !self.run_cl(&body, &mut f, &gid, depth)?.as_bool() { return Ok(GridVal::Bool(false)); } }
                Ok(GridVal::Bool(true))
            }
            OpId::Contains => Ok(GridVal::Bool(r(&a, 0).as_str_owned().contains(&r(&a, 1).as_str_owned()))),
            OpId::IndexOf => {
                let hay = r(&a, 0).as_str_owned(); let nd = r(&a, 1).as_str_owned();
                Ok(GridVal::Int(hay.find(&nd).map(|b| hay[..b].chars().count() as i64).unwrap_or(-1)))
            }
            OpId::LastIndexOf => {
                let hay = r(&a, 0).as_str_owned(); let nd = r(&a, 1).as_str_owned();
                Ok(GridVal::Int(hay.rfind(&nd).map(|b| hay[..b].chars().count() as i64).unwrap_or(-1)))
            }
            OpId::ExtractNums => Ok(GridVal::list(extract_nums(&r(&a, 0).as_str_owned()))),
            OpId::EvalArith => Ok(match eval_arith(&r(&a, 0).as_str_owned()) {
                Some(f) if f.is_finite() => {
                    if (f - f.round()).abs() < 1e-12 && f.abs() < 1e15 { GridVal::Int(f.round() as i64) } else { GridVal::Float(f) }
                }
                _ => GridVal::Null,
            }),
            OpId::Lower => Ok(GridVal::Str(r(&a, 0).as_str_owned().to_lowercase())),
            OpId::Upper => Ok(GridVal::Str(r(&a, 0).as_str_owned().to_uppercase())),
            OpId::Trim => Ok(GridVal::Str(r(&a, 0).as_str_owned().trim().to_string())),
            OpId::Split => Ok(GridVal::list(r(&a, 0).as_str_owned().split(&r(&a, 1).as_str_owned()).map(|p| GridVal::Str(p.to_string())).collect())),
            OpId::Join => {
                let sep = r(&a, 1).as_str_owned();
                let xs = match r(&a, 0) { GridVal::List(l) => l.as_slice(), _ => &[] };
                let mut out = String::new();
                for (i, v) in xs.iter().enumerate() {
                    if i > 0 { out.push_str(&sep); }
                    if let GridVal::Str(st) = v { out.push_str(st); } else { out.push_str(&v.as_str_owned()); }
                }
                Ok(GridVal::Str(out))
            }
            OpId::StartsWith => Ok(GridVal::Bool(r(&a, 0).as_str_owned().starts_with(&r(&a, 1).as_str_owned()))),
            OpId::Replace => Ok(GridVal::Str(r(&a, 0).as_str_owned().replace(&r(&a, 1).as_str_owned(), &r(&a, 2).as_str_owned()))),
            OpId::Chars => Ok(GridVal::list(r(&a, 0).as_str_owned().chars().map(|c| GridVal::Str(c.to_string())).collect())),
            OpId::CharCode => Ok(GridVal::Int(r(&a, 0).as_str_owned().chars().next().map(|c| c as u32 as i64).unwrap_or(0))),
            OpId::FromCharCode => Ok(GridVal::Str(char::from_u32(r(&a, 0).as_i64().max(0) as u32).map(|c| c.to_string()).unwrap_or_default())),
            OpId::Range => {
                let s = r(&a, 0).as_i64(); let e = r(&a, 1).as_i64();
                let count = (e - s).clamp(0, 4096) as usize;
                Ok(GridVal::list((0..count).map(|k| GridVal::Int(s + k as i64)).collect()))
            }
            OpId::NowSecs => {
                #[cfg(not(target_arch = "wasm32"))]
                { Ok(GridVal::Int(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0))) }
                #[cfg(target_arch = "wasm32")]
                {
                    extern "C" { fn k12_host_now_secs() -> f64; }
                    Ok(GridVal::Int(unsafe { k12_host_now_secs() } as i64))
                }
            }
            OpId::Str => Ok(GridVal::Str(r(&a, 0).as_str_owned())),
            OpId::Num => {
                let s = r(&a, 0).as_str_owned(); let f = s.trim().parse::<f64>().unwrap_or(0.0);
                Ok(if (f - f.round()).abs() < 1e-12 && !s.contains('.') { GridVal::Int(f.round() as i64) } else { GridVal::Float(f) })
            }
            OpId::JsonParse => json_parse(&r(&a, 0).as_str_owned()),
            OpId::JsonStr => Ok(GridVal::Str(r(&a, 0).to_json())),
            OpId::Sha256 => Ok(GridVal::Str(sha256_hex(&r(&a, 0).as_str_owned()))),
            OpId::Intern => Ok(GridVal::Int(self.word_lexicon.intern(&r(&a, 0).as_str_owned()) as i64)),
            OpId::Word => Ok(GridVal::Str(self.word_lexicon.word(r(&a, 0).as_i64() as u32).to_string())),
            OpId::WordId => {
                self.word_lexicon.ensure_index();
                Ok(match self.word_lexicon.index.get(&r(&a, 0).as_str_owned()) {
                    Some(&id) => GridVal::Int(id as i64),
                    None => GridVal::Int(-1),
                })
            }
            OpId::LexiconStats => Ok(self.word_lexicon.stats_val()),
            OpId::CallGrid => {
                let gid = r(&a, 0).as_str_owned(); let fname = r(&a, 1).as_str_owned();
                self.call_depth(&gid, &fname, if a.len() > 2 { &a[2..] } else { &[] }, depth + 1)
            }
            OpId::GridData => Ok(self.grids.get(&r(&a, 0).as_str_owned()).and_then(|gr| gr.data.get(&r(&a, 1).as_str_owned())).cloned().unwrap_or(GridVal::Null)),
            OpId::GridSetData => {
                let gid = r(&a, 0).as_str_owned(); let k = r(&a, 1).as_str_owned();
                let v = if a.len() > 2 { a.swap_remove(2) } else { GridVal::Null };
                self.grids.get_mut(&gid).ok_or_else(|| format!("unknown grid {gid}"))?.data.insert(k, v);
                Ok(GridVal::Bool(true))
            }
            OpId::GridMapGet => {
                let gid = r(&a, 0).as_str_owned(); let dk = r(&a, 1).as_str_owned(); let mk = r(&a, 2).as_str_owned();
                Ok(self.grids.get(&gid).and_then(|gr| gr.data.get(&dk)).and_then(|v| {
                    if let GridVal::Map(m) = v { m.get(&mk).cloned() } else { None }
                }).unwrap_or(GridVal::Null))
            }
            OpId::GridMapPut => {
                let gid = r(&a, 0).as_str_owned(); let dk = r(&a, 1).as_str_owned(); let mk = r(&a, 2).as_str_owned();
                let val = if a.len() > 3 { a.swap_remove(3) } else { GridVal::Null };
                let gr = self.grids.get_mut(&gid).ok_or_else(|| format!("unknown grid {gid}"))?;
                let slot = gr.data.entry(dk).or_insert_with(|| GridVal::map(BTreeMap::new()));
                if let GridVal::Map(m) = slot { Arc::make_mut(m).insert(mk, val); }
                else { let mut m = BTreeMap::new(); m.insert(mk, val); *slot = GridVal::map(m); }
                Ok(GridVal::Bool(true))
            }
            OpId::GridMapPut2 => {
                let gid = r(&a, 0).as_str_owned(); let dk = r(&a, 1).as_str_owned();
                let k1 = r(&a, 2).as_str_owned(); let k2 = r(&a, 3).as_str_owned();
                let val = if a.len() > 4 { a.swap_remove(4) } else { GridVal::Null };
                let gr = self.grids.get_mut(&gid).ok_or_else(|| format!("unknown grid {gid}"))?;
                let slot = gr.data.entry(dk).or_insert_with(|| GridVal::map(BTreeMap::new()));
                if !matches!(slot, GridVal::Map(_)) { *slot = GridVal::map(BTreeMap::new()); }
                if let GridVal::Map(outer) = slot {
                    let inner = Arc::make_mut(outer).entry(k1).or_insert_with(|| GridVal::map(BTreeMap::new()));
                    if !matches!(inner, GridVal::Map(_)) { *inner = GridVal::map(BTreeMap::new()); }
                    if let GridVal::Map(im) = inner { Arc::make_mut(im).insert(k2, val); }
                }
                Ok(GridVal::Bool(true))
            }
            OpId::GridSave => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    if let Some(p) = self.cold_path.clone() {
                        self.save_cold(&p)?;
                        Ok(GridVal::Bool(true))
                    } else {
                        Ok(GridVal::Bool(false))
                    }
                }
                #[cfg(target_arch = "wasm32")]
                { Ok(GridVal::Bool(false)) }
            }
            OpId::GridIds => Ok(GridVal::list(self.grids.keys().cloned().map(GridVal::Str).collect())),
            OpId::GridMeta => {
                let gid = r(&a, 0).as_str_owned();
                let _ = self.ensure_compiled(&gid);
                let Some(gr) = self.grids.get(&gid) else { return Ok(GridVal::Null); };
                let mut m = BTreeMap::new();
                m.insert("id".into(), GridVal::Str(gr.id.clone()));
                m.insert("sphere".into(), GridVal::Int(gr.sphere as i64));
                m.insert("bytes".into(), GridVal::Int(gr.bytes as i64));
                m.insert("sha256".into(), GridVal::Str(gr.sha256.clone()));
                m.insert("conduits".into(), GridVal::list(gr.conduits.iter().cloned().map(GridVal::Str).collect()));
                m.insert("fns".into(), GridVal::list(gr.fns.keys().cloned().map(GridVal::Str).collect()));
                m.insert("data_keys".into(), GridVal::list(gr.data.keys().cloned().map(GridVal::Str).collect()));
                Ok(GridVal::map(m))
            }
            OpId::GridSrc => Ok(self.grids.get(&r(&a, 0).as_str_owned()).map(|gr| GridVal::Str(gr.src.clone())).unwrap_or(GridVal::Null)),
            OpId::GridDefine => self.define_grid_atomic(&r(&a, 0).as_str_owned(), r(&a, 1).as_i64().clamp(1, 12) as u8, &r(&a, 2).as_str_owned()),
            OpId::TryGridDefine => match self.define_grid_atomic(&r(&a, 0).as_str_owned(), r(&a, 1).as_i64().clamp(1, 12) as u8, &r(&a, 2).as_str_owned()) {
                Ok(v) => Ok(v),
                Err(e) => {
                    let mut m = BTreeMap::new();
                    m.insert("ok".into(), GridVal::Bool(false));
                    m.insert("error".into(), GridVal::Str(e));
                    Ok(GridVal::map(m))
                }
            },
            OpId::GridDelete => {
                let gid = r(&a, 0).as_str_owned();
                let mut m = BTreeMap::new();
                if self.grids.remove(&gid).is_some() {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(ref p) = self.cold_path.clone() { self.save_cold(p)?; }
                    m.insert("ok".into(), GridVal::Bool(true));
                    m.insert("deleted".into(), GridVal::Str(gid));
                } else {
                    m.insert("ok".into(), GridVal::Bool(false));
                    m.insert("error".into(), GridVal::Str(format!("grid not found: {gid}")));
                }
                Ok(GridVal::map(m))
            }
            OpId::HttpFetch => {
                let url = r(&a, 0).as_str_owned();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let post = a.get(1).and_then(|v| match v {
                        GridVal::Null => None,
                        o => Some(o.as_str_owned()),
                    });
                    Ok(crate::host::host_http_fetch(&url, post.as_deref(), Some(self)))
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let mut m = BTreeMap::new();
                    m.insert("ok".into(), GridVal::Bool(false));
                    m.insert("url".into(), GridVal::Str(url));
                    m.insert("driver".into(), GridVal::Str("wasm".into()));
                    m.insert("error".into(), GridVal::Str("wasm_offline_vm".into()));
                    Ok(GridVal::map(m))
                }
            }
            OpId::UrlEncode => {
                let s = r(&a, 0).as_str_owned();
                let mut out = String::with_capacity(s.len() * 2);
                for b in s.bytes() {
                    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                        out.push(b as char);
                    } else if b == b' ' {
                        out.push_str("%20");
                    } else {
                        out.push('%');
                        const HEX: &[u8; 16] = b"0123456789ABCDEF";
                        out.push(HEX[(b >> 4) as usize] as char);
                        out.push(HEX[(b & 0x0f) as usize] as char);
                    }
                }
                Ok(GridVal::Str(out))
            }
            OpId::HttpFetchMany => {
                let urls: Vec<String> = match r(&a, 0) {
                    GridVal::List(xs) => xs.iter().take(8).map(|v| v.as_str_owned()).collect(),
                    v => {
                        let s = v.as_str_owned();
                        if s.is_empty() { vec![] } else { vec![s] }
                    }
                };
                let timeout = a.get(1).map(|v| v.as_i64()).unwrap_or(6).clamp(2, 10) as u64;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    Ok(crate::host::host_http_fetch_many(&urls, timeout, self))
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = timeout;
                    let mut out = Vec::with_capacity(urls.len());
                    for url in urls {
                        let mut m = BTreeMap::new();
                        m.insert("ok".into(), GridVal::Bool(false));
                        m.insert("url".into(), GridVal::Str(url));
                        m.insert("driver".into(), GridVal::Str("wasm".into()));
                        m.insert("error".into(), GridVal::Str("wasm_offline_vm".into()));
                        out.push(GridVal::map(m));
                    }
                    Ok(GridVal::list(out))
                }
            }
            OpId::BlobPut => {
                let id = r(&a, 0).as_str_owned();
                let raw = b64_decode(&r(&a, 1).as_str_owned())?;
                if raw.len() > GRID_MAX_BYTES { return Err(format!("blob exceeds 12KB: {}", raw.len())); }
                let sh = sha256_bytes_hex(&raw);
                let sz = raw.len() as i64;
                self.blobs.insert(id.clone(), Arc::new(raw));
                let mut m = BTreeMap::new();
                m.insert("ok".into(), GridVal::Bool(true));
                m.insert("id".into(), GridVal::Str(id));
                m.insert("bytes".into(), GridVal::Int(sz));
                m.insert("sha256".into(), GridVal::Str(sh));
                Ok(GridVal::map(m))
            }
            OpId::BlobGet => {
                let id = r(&a, 0).as_str_owned();
                Ok(self.blobs.get(&id).map(|b| GridVal::Str(b64_encode(b))).unwrap_or(GridVal::Null))
            }
            OpId::BlobList => {
                let pfx = if matches!(r(&a, 0), GridVal::Null) { String::new() } else { r(&a, 0).as_str_owned() };
                let ks = self.blobs.keys().filter(|k| k.starts_with(&pfx)).map(|k| GridVal::Str(k.clone())).collect();
                Ok(GridVal::list(ks))
            }
            OpId::BlobDel => {
                let id = r(&a, 0).as_str_owned();
                Ok(GridVal::Bool(self.blobs.remove(&id).is_some()))
            }
            OpId::FuzzyScan => {
                let qts: Vec<String> = match r(&a, 0) {
                    GridVal::List(xs) => xs.iter().map(|v| v.as_str_owned()).collect(),
                    _ => Vec::new(),
                };
                let exps: Vec<String> = match r(&a, 1) {
                    GridVal::List(xs) => xs.iter().map(|v| v.as_str_owned()).collect(),
                    _ => Vec::new(),
                };
                let em_map = match r(&a, 2) {
                    GridVal::Map(m) => m,
                    _ => return Ok(GridVal::list(Vec::new())),
                };
                let ks: Vec<String> = match r(&a, 3) {
                    GridVal::List(xs) => xs.iter().map(|v| v.as_str_owned()).collect(),
                    _ => Vec::new(),
                };
                if qts.is_empty() || ks.is_empty() {
                    return Ok(GridVal::list(Vec::new()));
                }
                let qst: Vec<String> = qts.iter().map(|q| fz_stem(q)).collect();
                let est: Vec<String> = exps.iter().map(|e| fz_stem(e)).collect();
                let q_info: Vec<(&str, usize, Option<char>, String)> = qts.iter().map(|q| {
                    let lq = q.chars().count();
                    let q0 = q.chars().next();
                    let p3: String = q.chars().take(3).collect();
                    (q.as_str(), lq, q0, p3)
                }).collect();
                let mut out = Vec::new();
                for k in &ks {
                    let Some(GridVal::Map(rec)) = em_map.get(k) else { continue; };
                    let txt = if let Some(rt) = rec.get("raw_text") {
                        rt.as_str_owned()
                    } else if let Some(GridVal::List(wids)) = rec.get("word_ids") {
                        let mut parts = Vec::with_capacity(wids.len());
                        for wid in wids.iter() {
                            let idx = wid.as_i64();
                            let w = if idx >= 0 { self.word_lexicon.words.get(idx as usize).map(|s| s.as_str()).unwrap_or("") } else { "" };
                            parts.push(w);
                        }
                        parts.join(" ")
                    } else {
                        String::new()
                    };
                    let combined = format!("{k} {txt}");
                    let dtl = fz_toks_uniq(&combined);
                    let dst: Vec<String> = dtl.iter().map(|d| fz_stem(d)).collect();
                    let dtl_set: std::collections::HashSet<&str> = dtl.iter().map(|s| s.as_str()).collect();
                    let dst_set: std::collections::HashSet<&str> = dst.iter().map(|s| s.as_str()).collect();
                    let kl = k.to_lowercase();
                    let exh = qts.iter().filter(|q| dtl_set.contains(q.as_str())).count();
                    let sth = qst.iter().filter(|sq| dst_set.contains(sq.as_str())).count();
                    let fzh = if exh == qts.len() {
                        0usize
                    } else {
                        q_info.iter().filter(|(q, lq, q0, p3)| {
                            if *lq < 4 || dtl_set.contains(*q) { return false; }
                            dtl.iter().any(|d| {
                                let ld = d.chars().count();
                                (ld as isize - *lq as isize).abs() <= 2
                                    && (d.chars().next() == *q0 || d.contains(p3.as_str()))
                                    && fz_tok_sim(q, d) >= 0.48
                            })
                        }).count()
                    };
                    let eph = est.iter().filter(|se| dst_set.contains(se.as_str())).count();
                    let kb = if qts.iter().any(|q| kl.contains(q.as_str())) { 1.0 } else { 0.0 };
                    let tot = 3.0 * (exh as f64) + 2.0 * (sth as f64) + 2.2 * (fzh as f64) + 0.65 * (eph as f64) + kb;
                    if exh > 0 || sth > 0 || fzh > 0 || eph >= 2 {
                        let mut m = BTreeMap::new();
                        m.insert("key".into(), GridVal::Str(k.clone()));
                        m.insert("raw".into(), GridVal::Float(tot));
                        m.insert("txt".into(), GridVal::Str(txt));
                        m.insert("dts".into(), GridVal::list(dtl.into_iter().map(GridVal::Str).collect()));
                        m.insert("sp".into(), rec.get("sphere").cloned().unwrap_or(GridVal::Null));
                        m.insert("eh".into(), GridVal::Int(exh as i64));
                        m.insert("fh".into(), GridVal::Int(fzh as i64));
                        m.insert("eph".into(), GridVal::Int(eph as i64));
                        out.push(GridVal::map(m));
                    }
                }
                Ok(GridVal::list(out))
            }
            OpId::FuzzyMaxsim => {
                let qts: Vec<String> = match r(&a, 0) {
                    GridVal::List(xs) => xs.iter().map(|v| v.as_str_owned()).collect(),
                    _ => Vec::new(),
                };
                let dts: Vec<String> = match r(&a, 1) {
                    GridVal::List(xs) => xs.iter().map(|v| v.as_str_owned()).collect(),
                    _ => Vec::new(),
                };
                let exps: Vec<String> = match r(&a, 2) {
                    GridVal::List(xs) => xs.iter().map(|v| v.as_str_owned()).collect(),
                    _ => Vec::new(),
                };
                let key_low = r(&a, 3).as_str_owned();
                let phrase_low = r(&a, 4).as_str_owned();
                let txt_low = r(&a, 5).as_str_owned();
                let dt_set: std::collections::HashSet<&str> = dts.iter().map(|s| s.as_str()).collect();
                let dt_stems: std::collections::HashSet<String> = dts.iter().map(|d| fz_stem(d)).collect();
                let (mut sum, mut hits, mut ex, mut fz) = (0.0f64, 0i64, 0i64, 0i64);
                for q in &qts {
                    let best = dts.iter().map(|dt| fz_tok_sim(q, dt)).fold(0.0f64, f64::max);
                    sum += best;
                    if best >= 0.48 { hits += 1; }
                    if best >= 0.94 { ex += 1; }
                    if best >= 0.48 && best < 0.94 { fz += 1; }
                }
                let ex_hits = exps.iter().filter(|e| dt_set.contains(e.as_str()) || dt_stems.contains(&fz_stem(e))).count() as i64;
                let denom = qts.len().max(1) as f64;
                let cov = (hits as f64) / denom;
                let avg = sum / denom;
                let ph_b = if phrase_low.chars().count() >= 4 && txt_low.contains(&phrase_low) { 0.35 } else { 0.0 };
                let ky_b = if phrase_low.chars().count() >= 3 && key_low.contains(&phrase_low) { 0.40 } else { 0.0 };
                let ex_b = (0.14 * (ex_hits as f64)).min(0.45);
                let mut m = BTreeMap::new();
                m.insert("ms".into(), GridVal::Float(avg + ph_b + ky_b + ex_b));
                m.insert("cov".into(), GridVal::Float(cov));
                m.insert("ex".into(), GridVal::Int(ex));
                m.insert("fz".into(), GridVal::Int(fz));
                m.insert("eh".into(), GridVal::Int(ex_hits));
                Ok(GridVal::map(m))
            }
        }
    }
    pub fn define_grid_atomic(&mut self, gid: &str, sp: u8, src: &str) -> Result<GridVal, String> {
        let prev = self.grids.get(gid).cloned();
        self.register_source_opts(src, Some(gid), Some(sp), true)?;
        let tests = self.grids.get(gid).map(|gr| gr.tests.clone()).unwrap_or_default();
        for (tname, ce) in tests {
            let mut frame = vec![GridVal::Null; ce.frame_size];
            match self.eval_expr(&ce.expr, &mut frame, gid, 0) {
                Ok(v) if v.as_bool() => {}
                Ok(v) => {
                    if let Some(p) = prev { self.grids.insert(gid.to_string(), p); } else { self.grids.remove(gid); }
                    return Err(format!("grid-define rollback: {gid}::{tname} failed (got: {})", v.to_json()));
                }
                Err(e) => {
                    if let Some(p) = prev { self.grids.insert(gid.to_string(), p); } else { self.grids.remove(gid); }
                    return Err(format!("grid-define rollback: {gid}::{tname} error ({e})"));
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(ref p) = self.cold_path.clone() { self.save_cold(p)?; }
        let mut m = BTreeMap::new();
        m.insert("ok".into(), GridVal::Bool(true));
        m.insert("grid".into(), GridVal::Str(gid.to_string()));
        m.insert("sphere".into(), GridVal::Int(sp as i64));
        m.insert("bytes".into(), GridVal::Int(src.len() as i64));
        Ok(GridVal::map(m))
    }
    pub fn verify_all(&mut self) -> VerifyReport {
        let ids: Vec<String> = self.grids.keys().cloned().collect();
        self.verify_grids(&ids)
    }
    pub fn verify_grids(&mut self, ids: &[String]) -> VerifyReport {
        let (mut passed, mut failed, mut raw_total, mut max_bytes) = (0usize, 0usize, 0usize, 0usize);
        let (mut failures, mut valid) = (Vec::new(), Vec::new());
        let mut weights: Vec<(String, u8, usize)> = Vec::new();
        for id in ids {
            if !self.grids.contains_key(id) { failed += 1; failures.push(format!("{id}::missing")); continue; }
            if let Err(e) = self.ensure_compiled(id) { failed += 1; failures.push(format!("{id}::compile ({e})")); continue; }
            let Some((bytes, tests)) = self.grids.get(id).map(|g| (g.bytes, g.tests.len())) else { continue; };
            raw_total += bytes;
            if bytes > max_bytes { max_bytes = bytes; }
            if bytes > GRID_MAX_BYTES { failed += 1; failures.push(format!("{id}::size_12kb")); continue; }
            if tests > 0 {
                let prio = match id.as_str() {
                    "BD12_PURE" | "BD12_PURE_B" | "BD12_PURE_C" | "SL12" | "OPT12" | "LB12" | "CH12_ENG" | "MOG12" | "QA12" | "AD12" => 1u8,
                    _ => 0u8,
                };
                weights.push((id.clone(), prio, tests * 1024 + bytes));
            }
        }
        weights.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)).then_with(|| a.0.cmp(&b.0)));
        valid.extend(weights.into_iter().map(|(id, _, _)| id));
        let mut timings_ms: Vec<(String, u64)> = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        if valid.len() >= 2 {
            let all_ids: Vec<String> = self.grids.keys().cloned().collect();
            for gid in &all_ids { let _ = self.ensure_compiled(gid); }
            let nw = std::thread::available_parallelism().map(|n| n.get().min(12)).unwrap_or(4).min(valid.len());
            let base = &*self;
            let cursor = std::sync::atomic::AtomicUsize::new(0);
            let results: Vec<(usize, usize, Vec<String>, Vec<(String, u64)>)> = std::thread::scope(|s| {
                let handles: Vec<_> = (0..nw).map(|_| {
                    let slice = &valid;
                    let cur = &cursor;
                    s.spawn(move || {
                        let mut fab = base.clone();
                        fab.cold_path = None;
                        let (mut p, mut f, mut fl, mut tm) = (0usize, 0usize, Vec::new(), Vec::new());
                        loop {
                            let idx = cur.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if idx >= slice.len() { break; }
                            let id = &slice[idx];
                            let Some(tests) = fab.grids.get(id).map(|g| g.tests.clone()) else { continue; };
                            let t0 = std::time::Instant::now();
                            for (tn, ce) in tests {
                                let mut frame = vec![GridVal::Null; ce.frame_size];
                                match fab.eval_expr(&ce.expr, &mut frame, id, 0) {
                                    Ok(v) if v.as_bool() => p += 1,
                                    Ok(_) => { f += 1; fl.push(format!("{id}::{tn} (false)")); }
                                    Err(e) => { f += 1; fl.push(format!("{id}::{tn} ({e})")); }
                                }
                            }
                            tm.push((id.clone(), t0.elapsed().as_millis() as u64));
                        }
                        (p, f, fl, tm)
                    })
                }).collect();
                handles.into_iter().map(|h| h.join().unwrap_or_else(|_| (0, 1, vec!["worker::panic".into()], Vec::new()))).collect()
            });
            for (p, f, fl, tm) in results { passed += p; failed += f; failures.extend(fl); timings_ms.extend(tm); }
            failures.sort();
            timings_ms.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            return VerifyReport { ok: failed == 0, grids: ids.len(), passed, failed, raw_total_bytes: raw_total, max_capsule_bytes: max_bytes, failures, timings_ms };
        }
        for id in &valid {
            let Some(tests) = self.grids.get(id).map(|g| g.tests.clone()) else { continue; };
            #[cfg(not(target_arch = "wasm32"))]
            let t0 = std::time::Instant::now();
            for (tn, ce) in tests {
                let mut frame = vec![GridVal::Null; ce.frame_size];
                match self.eval_expr(&ce.expr, &mut frame, id, 0) {
                    Ok(v) if v.as_bool() => passed += 1,
                    Ok(_) => { failed += 1; failures.push(format!("{id}::{tn} (false)")); }
                    Err(e) => { failed += 1; failures.push(format!("{id}::{tn} ({e})")); }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            let ms = t0.elapsed().as_millis() as u64;
            #[cfg(target_arch = "wasm32")]
            let ms = 0u64;
            timings_ms.push((id.clone(), ms));
        }
        timings_ms.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        VerifyReport { ok: failed == 0, grids: ids.len(), passed, failed, raw_total_bytes: raw_total, max_capsule_bytes: max_bytes, failures, timings_ms }
    }
    pub fn pack_fabric(&self) -> Vec<u8> {
        self.pack_fabric_impl(false)
    }
    pub fn pack_fabric_public(&self) -> Vec<u8> {
        self.pack_fabric_impl(true)
    }
    fn is_secret_key(k: &str) -> bool {
        let kl = k.to_ascii_lowercase();
        kl.contains("secret") || kl.contains("token") || kl.contains("password") || kl.contains("private_key")
    }
    fn collect_secret_words(v: &GridVal, out: &mut std::collections::HashSet<String>) {
        match v {
            GridVal::Str(s) => {
                let mut cur = String::new();
                for ch in s.to_ascii_lowercase().chars() {
                    if ch.is_ascii_alphanumeric() || ch == '_' { cur.push(ch); }
                    else if !cur.is_empty() { if cur.len() >= 4 { out.insert(cur.clone()); } cur.clear(); }
                }
                if cur.len() >= 4 { out.insert(cur); }
            }
            GridVal::List(xs) => for x in xs.iter() { Self::collect_secret_words(x, out); },
            GridVal::Map(m) => for val in m.values() { Self::collect_secret_words(val, out); },
            _ => {}
        }
    }
    fn lz4_pack(src: &[u8]) -> Vec<u8> {
        let (n, mut out, mut ht, mut ip, mut anchor) = (src.len(), Vec::with_capacity(src.len() / 2 + 64), vec![0usize; 16384], 0usize, 0usize);
        let emit_len = |out: &mut Vec<u8>, mut l: usize| { while l >= 255 { out.push(255); l -= 255; } out.push(l as u8); };
        while ip + 12 < n {
            let v = u32::from_le_bytes([src[ip], src[ip+1], src[ip+2], src[ip+3]]);
            let h = ((v.wrapping_mul(2654435761)) >> 18) as usize;
            let cand = ht[h]; ht[h] = ip;
            if cand < ip && ip - cand <= 65535 && src[cand..cand+4] == src[ip..ip+4] {
                let mut ml = 4usize; while ip + ml < n - 5 && src[cand + ml] == src[ip + ml] { ml += 1; }
                let (ll, ml4) = (ip - anchor, ml - 4);
                out.push(((ll.min(15) as u8) << 4) | (ml4.min(15) as u8));
                if ll >= 15 { emit_len(&mut out, ll - 15); }
                out.extend_from_slice(&src[anchor..ip]); out.extend_from_slice(&((ip - cand) as u16).to_le_bytes());
                if ml4 >= 15 { emit_len(&mut out, ml4 - 15); }
                ip += ml; anchor = ip;
            } else { ip += 1; }
        }
        let ll = n - anchor; out.push((ll.min(15) as u8) << 4);
        if ll >= 15 { emit_len(&mut out, ll - 15); }
        out.extend_from_slice(&src[anchor..n]); out
    }
    fn lz4_unpack(src: &[u8], raw_len: usize) -> Result<Vec<u8>, String> {
        if raw_len > 1024 * 1024 * 1024 { return Err("K12F v5 raw_len too large".into()); }
        let (mut out, mut ip) = (Vec::with_capacity(raw_len), 0usize);
        while ip < src.len() {
            let tok = src[ip]; ip += 1; let mut ll = (tok >> 4) as usize;
            if ll == 15 { loop { if ip >= src.len() { return Err("K12F v5 trunc".into()); } let b = src[ip] as usize; ip += 1; ll += b; if b != 255 { break; } } }
            if ip + ll > src.len() { return Err("K12F v5 trunc lit".into()); }
            out.extend_from_slice(&src[ip..ip+ll]); ip += ll;
            if ip >= src.len() { break; }
            if ip + 2 > src.len() { return Err("K12F v5 trunc off".into()); }
            let dist = u16::from_le_bytes([src[ip], src[ip+1]]) as usize; ip += 2;
            if dist == 0 || dist > out.len() { return Err("K12F v5 bad dist".into()); }
            let mut ml = (tok & 15) as usize + 4;
            if (tok & 15) == 15 { loop { if ip >= src.len() { return Err("K12F v5 trunc ml".into()); } let b = src[ip] as usize; ip += 1; ml += b; if b != 255 { break; } } }
            if out.len() + ml > raw_len { return Err("K12F v5 overflow".into()); }
            let start = out.len() - dist; for i in 0..ml { let b = out[start + i]; out.push(b); }
        }
        if out.len() != raw_len { return Err(format!("K12F v5 size mismatch: {} vs {raw_len}", out.len())); }
        Ok(out)
    }
    fn pack_fabric_impl(&self, strip_secrets: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut secret_words = std::collections::HashSet::new();
        if strip_secrets {
            for g in self.grids.values() { for (k, v) in &g.data { if Self::is_secret_key(k) { Self::collect_secret_words(v, &mut secret_words); } } }
        }
        let mut freq: HashMap<&str, usize> = HashMap::new();
        for g in self.grids.values() { for t in &g.raw_tokens { *freq.entry(t.as_str()).or_insert(0) += 1; } }
        let mut sorted_words: Vec<(&str, usize)> = freq.into_iter().collect();
        sorted_words.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let mut wmap: HashMap<&str, u32> = HashMap::with_capacity(sorted_words.len());
        for (i, &(w, _)) in sorted_words.iter().enumerate() { wmap.insert(w, i as u32); }
        out.extend_from_slice(b"K12F");
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&(sorted_words.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.grids.len() as u32).to_le_bytes());
        for &(w, _) in &sorted_words { out.extend_from_slice(&(w.len() as u16).to_le_bytes()); out.extend_from_slice(w.as_bytes()); }
        for g in self.grids.values() {
            out.extend_from_slice(&(g.id.len() as u16).to_le_bytes()); out.extend_from_slice(g.id.as_bytes());
            out.push(g.sphere); out.extend_from_slice(&hex_to_32(&g.sha256).unwrap_or([0u8; 32]));
            out.extend_from_slice(&(g.bytes as u32).to_le_bytes()); out.extend_from_slice(&(g.raw_tokens.len() as u32).to_le_bytes());
            for t in &g.raw_tokens {
                let mut v = wmap.get(t.as_str()).copied().unwrap_or(0);
                loop { let b = (v & 0x7f) as u8; v >>= 7; if v == 0 { out.push(b); break; } else { out.push(b | 0x80); } }
            }
        }
        out.extend_from_slice(&(self.word_lexicon.total_refs as u64).to_le_bytes());
        out.extend_from_slice(&(self.word_lexicon.raw_bytes as u64).to_le_bytes());
        out.extend_from_slice(&(self.word_lexicon.words.len() as u32).to_le_bytes());
        for w in &self.word_lexicon.words {
            if strip_secrets && secret_words.contains(w) { out.extend_from_slice(&0u16.to_le_bytes()); }
            else { out.extend_from_slice(&(w.len() as u16).to_le_bytes()); out.extend_from_slice(w.as_bytes()); }
        }
        out.extend_from_slice(&(self.grids.len() as u32).to_le_bytes());
        for g in self.grids.values() {
            out.extend_from_slice(&(g.id.len() as u16).to_le_bytes()); out.extend_from_slice(g.id.as_bytes());
            let entries: Vec<(&String, &GridVal)> = g.data.iter().filter(|(k, _)| !strip_secrets || !Self::is_secret_key(k)).collect();
            out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
            for (k, v) in entries {
                out.extend_from_slice(&(k.len() as u16).to_le_bytes()); out.extend_from_slice(k.as_bytes());
                if strip_secrets && g.id == "MC12" && k == "require_lease" { encode_val(&GridVal::Bool(true), &mut out); } else { encode_val(v, &mut out); }
            }
        }
        out.extend_from_slice(&(self.blobs.len() as u32).to_le_bytes());
        for (id, data) in &self.blobs {
            out.extend_from_slice(&(id.len() as u16).to_le_bytes()); out.extend_from_slice(id.as_bytes());
            out.extend_from_slice(&sha256_bytes(data)); out.extend_from_slice(&(data.len() as u32).to_le_bytes()); out.extend_from_slice(data);
        }
        out.extend_from_slice(b"BC12"); out.extend_from_slice(&(self.grids.len() as u32).to_le_bytes());
        for g in self.grids.values() {
            let parsed_bc = if g.compiled { None } else { parse_sexp(&g.src).ok().and_then(|fs| fs.into_iter().next()).and_then(|gf| match gf { Sexp::List(items) if items.len() >= 2 => parse_grid_defs(&items, false).ok(), _ => None }) };
            let (cs_ref, fns_ref, ts_ref) = match parsed_bc.as_ref() { Some((_, c, _, f, t)) => (c, f, t), None => (&g.conduits, &g.fns, &g.tests) };
            put_str(&g.id, &mut out); put_uvar(cs_ref.len() as u64, &mut out); for c in cs_ref { put_str(c, &mut out); }
            put_uvar(fns_ref.len() as u64, &mut out);
            for (nm, cf) in fns_ref { put_str(nm, &mut out); put_uvar(cf.arity as u64, &mut out); put_uvar(cf.frame_size as u64, &mut out); put_uvar(cf.body.len() as u64, &mut out); for e in &cf.body { enc_expr(e, &mut out); } }
            put_uvar(ts_ref.len() as u64, &mut out);
            for (tn, ce) in ts_ref { put_str(tn, &mut out); put_uvar(ce.frame_size as u64, &mut out); enc_expr(&ce.expr, &mut out); }
        }
        let comp = Self::lz4_pack(&out);
        let mut v6 = Vec::with_capacity(10 + comp.len());
        v6.extend_from_slice(b"K12F"); v6.extend_from_slice(&6u16.to_le_bytes()); v6.extend_from_slice(&(out.len() as u32).to_le_bytes()); v6.extend_from_slice(&comp); v6
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_cold(&mut self, path: &Path) -> Result<(), String> {
        if crate::sandbox::is_ephemeral() {
            return Ok(());
        }
        let bytes = self.pack_fabric();
        let tmp = path.with_extension("k12f.tmp");
        fs::write(&tmp, &bytes).map_err(|e| format!("write tmp: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("rename tmp: {e}"))?;
        if self.cold_path.as_deref() == Some(path) {
            self.last_sig = file_sig(path);
        }
        Ok(())
    }
    pub fn load_fabric(buf: &[u8]) -> Result<Self, String> {
        if buf.len() >= 10 && &buf[0..4] == b"K12F" && matches!(u16::from_le_bytes([buf[4], buf[5]]), 5 | 6) {
            let raw_len = u32::from_le_bytes(buf[6..10].try_into().unwrap()) as usize;
            return Self::load_fabric(&Self::lz4_unpack(&buf[10..], raw_len)?);
        }
        let mut off = 0usize;
        let need = |o: usize, n: usize| if o + n > buf.len() { Err("truncated K12F".to_string()) } else { Ok(()) };
        need(off, 14)?;
        if &buf[off..off+4] != b"K12F" { return Err("bad K12F magic".into()); }
        off += 4;
        let ver = u16::from_le_bytes([buf[off], buf[off+1]]); off += 2;
        if ver < 1 || ver > 4 { return Err(format!("bad K12F ver {ver}")); }
        let wc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
        let gc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
        let mut words = Vec::with_capacity(wc);
        for _ in 0..wc {
            need(off, 2)?;
            let l = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2;
            need(off, l)?;
            words.push(String::from_utf8_lossy(&buf[off..off+l]).to_string()); off += l;
        }
        let mut fab = Self::default();
        let eval_data = ver == 1;
        let mut src_total_refs = 0usize;
        let mut src_raw_bytes = 0usize;
        for _ in 0..gc {
            need(off, 2)?;
            let il = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2;
            need(off, il + 41)?;
            let id = String::from_utf8_lossy(&buf[off..off+il]).to_string(); off += il;
            let sp = buf[off]; off += 1;
            let mut sh = String::with_capacity(64);
            for &b in &buf[off..off+32] { sh.push_str(&format!("{b:02x}")); }
            off += 32;
            let rl = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
            let tc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
            let mut src = String::with_capacity(rl);
            let mut raw_tokens = Vec::with_capacity(tc);
            for _ in 0..tc {
                let wid = if ver >= 4 {
                    let (mut v, mut shift) = (0u32, 0u32);
                    loop {
                        need(off, 1)?;
                        let b = buf[off]; off += 1;
                        v |= ((b & 0x7f) as u32) << shift;
                        if (b & 0x80) == 0 { break; }
                        shift += 7;
                    }
                    v as usize
                } else {
                    need(off, 4)?;
                    let w = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4; w
                };
                if let Some(w) = words.get(wid) { src.push_str(w); raw_tokens.push(w.clone()); }
            }
            if src.len() != rl || sha256_hex(&src) != sh { return Err(format!("integrity mismatch: {id}")); }
            src_total_refs += raw_tokens.len();
            src_raw_bytes += rl;
            if eval_data {
                fab.register_source_opts(&src, Some(&id), Some(sp), true)?;
            } else {
                fab.grids.insert(id.clone(), GridCapsule {
                    id, sphere: sp, conduits: Vec::new(), src, bytes: rl, sha256: sh,
                    data: BTreeMap::new(), fns: BTreeMap::new(), tests: Vec::new(), raw_tokens, compiled: false,
                });
            }
        }
        if !eval_data {
            fab.lexicon = UnifiedLexicon { words, index: HashMap::new(), total_refs: src_total_refs, raw_bytes: src_raw_bytes };
        }
        if ver >= 2 {
            need(off, 20)?;
            let total_refs = u64::from_le_bytes(buf[off..off+8].try_into().unwrap()) as usize; off += 8;
            let raw_bytes = u64::from_le_bytes(buf[off..off+8].try_into().unwrap()) as usize; off += 8;
            let wwc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
            let mut wwords = Vec::with_capacity(wwc);
            for _ in 0..wwc { need(off, 2)?; let l = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2; need(off, l)?; wwords.push(String::from_utf8_lossy(&buf[off..off+l]).to_string()); off += l; }
            fab.word_lexicon = UnifiedLexicon { words: wwords, index: HashMap::new(), total_refs, raw_bytes };
            need(off, 4)?; let sc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
            for _ in 0..sc {
                need(off, 2)?; let il = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2; need(off, il + 4)?;
                let id = String::from_utf8_lossy(&buf[off..off+il]).to_string(); off += il;
                let dc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
                let mut dmap = BTreeMap::new();
                for _ in 0..dc { need(off, 2)?; let kl = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2; need(off, kl)?; let k = String::from_utf8_lossy(&buf[off..off+kl]).to_string(); off += kl; dmap.insert(k, decode_val(buf, &mut off, 0)?); }
                if let Some(g) = fab.grids.get_mut(&id) { g.data = dmap; }
            }
            if ver >= 3 && off + 4 <= buf.len() {
                let bc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
                for _ in 0..bc {
                    need(off, 2)?; let il = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2; need(off, il + 36)?;
                    let id = String::from_utf8_lossy(&buf[off..off+il]).to_string(); off += il;
                    let sh = &buf[off..off+32]; off += 32;
                    let dl = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
                    if dl > GRID_MAX_BYTES { return Err(format!("blob exceeds 12KB: {id}")); }
                    need(off, dl)?; let data = buf[off..off+dl].to_vec(); off += dl;
                    if sha256_bytes(&data) != sh { return Err(format!("blob integrity mismatch: {id}")); }
                    fab.blobs.insert(id, Arc::new(data));
                }
            }
            if off + 8 <= buf.len() && &buf[off..off+4] == b"BC12" {
                off += 4;
                let ng = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
                for _ in 0..ng {
                    let id = get_str(buf, &mut off)?;
                    let nc = get_uvar(buf, &mut off)? as usize;
                    let mut cs = Vec::with_capacity(nc); for _ in 0..nc { cs.push(get_str(buf, &mut off)?); }
                    let nf = get_uvar(buf, &mut off)? as usize;
                    let mut fns = BTreeMap::new();
                    for _ in 0..nf {
                        let nm = get_str(buf, &mut off)?; let arity = get_uvar(buf, &mut off)? as usize; let fs = get_uvar(buf, &mut off)? as usize;
                        let bl = get_uvar(buf, &mut off)? as usize;
                        let mut body = Vec::with_capacity(bl); for _ in 0..bl { body.push(dec_expr(buf, &mut off, 0)?); }
                        fns.insert(nm, Arc::new(CompiledFn { arity, frame_size: fs, body }));
                    }
                    let nt = get_uvar(buf, &mut off)? as usize;
                    let mut tests = Vec::with_capacity(nt);
                    for _ in 0..nt { let tn = get_str(buf, &mut off)?; let fs = get_uvar(buf, &mut off)? as usize; tests.push((tn, CompiledExpr { frame_size: fs, expr: dec_expr(buf, &mut off, 0)? })); }
                    if let Some(g) = fab.grids.get_mut(&id) { g.conduits = cs; g.fns = fns; g.tests = tests; g.compiled = true; }
                }
            }
        }
        Ok(fab)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_cold(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        let mut fab = Self::load_fabric(&bytes)?;
        fab.cold_path = Some(path.to_path_buf());
        fab.last_sig = file_sig(path);
        Ok(fab)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn refresh_if_stale(&mut self) -> Result<bool, String> {
        if crate::sandbox::is_ephemeral() {
            return Ok(false);
        }
        let Some(path) = self.cold_path.clone() else { return Ok(false); };
        let disk_sig = file_sig(&path);
        if disk_sig.is_some() && disk_sig != self.last_sig {
            let mut fresh = Self::open_cold(&path)?;
            fresh.last_sig = disk_sig;
            *self = fresh;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}
pub fn extract_nums(s: &str) -> Vec<GridVal> {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0usize);
    while i < b.len() {
        let neg = b[i] == b'-' && i + 1 < b.len() && b[i + 1].is_ascii_digit() && (i == 0 || matches!(b[i - 1], b' ' | b'(' | b'=' | b':' | b',' | b'$'));
        if neg || b[i].is_ascii_digit() {
            let st = i; if neg { i += 1; } let mut dot = false;
            while i < b.len() && (b[i].is_ascii_digit() || (b[i] == b',' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) || (b[i] == b'.' && !dot && b.get(i + 1).is_some_and(u8::is_ascii_digit))) { if b[i] == b'.' { dot = true; } i += 1; }
            let cl: String = s[st..i].chars().filter(|&c| c != ',').collect();
            if dot { if let Ok(f) = cl.parse() { out.push(GridVal::Float(f)); } } else if let Ok(v) = cl.parse() { out.push(GridVal::Int(v)); }
        } else { i += 1; }
    }
    out
}
pub fn eval_arith(raw: &str) -> Option<f64> {
    let s: String = raw.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    if s.is_empty() || !s.chars().any(|c| c.is_ascii_digit()) || !s.chars().all(|c| c.is_ascii_digit() || matches!(c, '+'|'-'|'*'|'/'|'^'|'('|')'|'.')) { return None; }
    struct Arith<'a> { b: &'a [u8], i: usize }
    impl<'a> Arith<'a> {
        fn expr(&mut self) -> Option<f64> { let mut v = self.term()?; while self.i < self.b.len() { match self.b[self.i] { b'+' => { self.i += 1; v += self.term()?; }, b'-' => { self.i += 1; v -= self.term()?; }, _ => break } } Some(v) }
        fn term(&mut self) -> Option<f64> { let mut v = self.power()?; while self.i < self.b.len() { match self.b[self.i] { b'*' => { self.i += 1; v *= self.power()?; }, b'/' => { self.i += 1; let d = self.power()?; if d.abs() < 1e-18 { return None; } v /= d; }, _ => break } } Some(v) }
        fn power(&mut self) -> Option<f64> { let base = self.unary()?; if self.b.get(self.i) == Some(&b'^') { self.i += 1; Some(base.powf(self.power()?)) } else { Some(base) } }
        fn unary(&mut self) -> Option<f64> {
            match self.b.get(self.i) {
                Some(b'-') => { self.i += 1; Some(-self.unary()?) }
                Some(b'+') => { self.i += 1; self.unary() }
                Some(b'(') => { self.i += 1; let v = self.expr()?; if self.b.get(self.i) != Some(&b')') { return None; } self.i += 1; Some(v) }
                _ => { let st = self.i; while self.i < self.b.len() && (self.b[self.i].is_ascii_digit() || self.b[self.i] == b'.') { self.i += 1; } if self.i == st { None } else { std::str::from_utf8(&self.b[st..self.i]).ok()?.parse().ok() } }
            }
        }
    }
    let mut p = Arith { b: s.as_bytes(), i: 0 }; let val = p.expr()?;
    (p.i == p.b.len() && val.is_finite()).then_some(val)
}
fn put_uvar(mut v: u64, o: &mut Vec<u8>) { loop { let b = (v & 0x7f) as u8; v >>= 7; if v == 0 { o.push(b); break; } o.push(b | 0x80); } }
fn get_uvar(b: &[u8], off: &mut usize) -> Result<u64, String> {
    let (mut v, mut sh) = (0u64, 0u32);
    loop { if *off >= b.len() || sh >= 64 { return Err("bad uvar".into()); } let x = b[*off]; *off += 1; v |= ((x & 0x7f) as u64) << sh; if x & 0x80 == 0 { return Ok(v); } sh += 7; }
}
fn put_str(s: &str, o: &mut Vec<u8>) { put_uvar(s.len() as u64, o); o.extend_from_slice(s.as_bytes()); }
fn get_str(b: &[u8], off: &mut usize) -> Result<String, String> {
    let l = get_uvar(b, off)? as usize; if *off + l > b.len() { return Err("trunc str".into()); }
    let s = String::from_utf8_lossy(&b[*off..*off+l]).to_string(); *off += l; Ok(s)
}
fn enc_expr(e: &Expr, o: &mut Vec<u8>) {
    match e {
        Expr::Null => o.push(0), Expr::Bool(v) => { o.push(1); o.push(*v as u8); }
        Expr::Int(i) => { o.push(2); o.extend_from_slice(&i.to_le_bytes()); }
        Expr::Float(f) => { o.push(3); o.extend_from_slice(&f.to_le_bytes()); }
        Expr::Str(s) => { o.push(4); put_str(s, o); }
        Expr::Local(s) => { o.push(5); put_uvar(*s as u64, o); }
        Expr::Unbound(s) => { o.push(6); put_str(s, o); }
        Expr::Quote(v) => { o.push(7); encode_val(v, o); }
        Expr::Do(es) => { o.push(8); put_uvar(es.len() as u64, o); for x in es { enc_expr(x, o); } }
        Expr::If(c, t, el) => { o.push(9); enc_expr(c, o); enc_expr(t, o); o.push(el.is_some() as u8); if let Some(x) = el { enc_expr(x, o); } }
        Expr::Cond(bs) => { o.push(10); put_uvar(bs.len() as u64, o); for (c, v) in bs { enc_expr(c, o); enc_expr(v, o); } }
        Expr::And(es) => { o.push(11); put_uvar(es.len() as u64, o); for x in es { enc_expr(x, o); } }
        Expr::Or(es) => { o.push(12); put_uvar(es.len() as u64, o); for x in es { enc_expr(x, o); } }
        Expr::Let { bindings, body } => { o.push(13); put_uvar(bindings.len() as u64, o); for (s, x) in bindings { put_uvar(*s as u64, o); enc_expr(x, o); } put_uvar(body.len() as u64, o); for x in body { enc_expr(x, o); } }
        Expr::Lam { arity, frame_size, captures, body } => { o.push(14); put_uvar(*arity as u64, o); put_uvar(*frame_size as u64, o); put_uvar(captures.len() as u64, o); for (a, b) in captures { put_uvar(*a as u64, o); put_uvar(*b as u64, o); } put_uvar(body.len() as u64, o); for x in body.iter() { enc_expr(x, o); } }
        Expr::Op(op, args) => { o.push(15); o.push(*op as u8); put_uvar(args.len() as u64, o); for x in args { enc_expr(x, o); } }
        Expr::LocalCall(nm, args) => { o.push(16); put_str(nm, o); put_uvar(args.len() as u64, o); for x in args { enc_expr(x, o); } }
    }
}
fn dec_expr(b: &[u8], off: &mut usize, d: u8) -> Result<Expr, String> {
    if d > 96 || *off >= b.len() { return Err("bc depth/eof".into()); }
    let tag = b[*off]; *off += 1;
    let dv = |b: &[u8], off: &mut usize| -> Result<Vec<Expr>, String> { let n = get_uvar(b, off)? as usize; let mut v = Vec::with_capacity(n.min(64)); for _ in 0..n { v.push(dec_expr(b, off, d + 1)?); } Ok(v) };
    Ok(match tag {
        0 => Expr::Null,
        1 => { if *off >= b.len() { return Err("trunc bool".into()); } let v = b[*off] != 0; *off += 1; Expr::Bool(v) }
        2 => { if *off + 8 > b.len() { return Err("trunc i64".into()); } let v = i64::from_le_bytes(b[*off..*off+8].try_into().unwrap()); *off += 8; Expr::Int(v) }
        3 => { if *off + 8 > b.len() { return Err("trunc f64".into()); } let v = f64::from_le_bytes(b[*off..*off+8].try_into().unwrap()); *off += 8; Expr::Float(v) }
        4 => Expr::Str(get_str(b, off)?),
        5 => Expr::Local(get_uvar(b, off)? as usize),
        6 => Expr::Unbound(get_str(b, off)?),
        7 => Expr::Quote(decode_val(b, off, 0)?),
        8 => Expr::Do(dv(b, off)?),
        9 => { let c = dec_expr(b, off, d + 1)?; let t = dec_expr(b, off, d + 1)?; if *off >= b.len() { return Err("trunc if".into()); } let has = b[*off] != 0; *off += 1; let el = if has { Some(Box::new(dec_expr(b, off, d + 1)?)) } else { None }; Expr::If(Box::new(c), Box::new(t), el) }
        10 => { let n = get_uvar(b, off)? as usize; let mut v = Vec::with_capacity(n.min(32)); for _ in 0..n { v.push((dec_expr(b, off, d + 1)?, dec_expr(b, off, d + 1)?)); } Expr::Cond(v) }
        11 => Expr::And(dv(b, off)?),
        12 => Expr::Or(dv(b, off)?),
        13 => { let nb = get_uvar(b, off)? as usize; let mut bs = Vec::with_capacity(nb.min(32)); for _ in 0..nb { bs.push((get_uvar(b, off)? as usize, dec_expr(b, off, d + 1)?)); } Expr::Let { bindings: bs, body: dv(b, off)? } }
        14 => { let arity = get_uvar(b, off)? as usize; let fs = get_uvar(b, off)? as usize; let nc = get_uvar(b, off)? as usize; let mut cs = Vec::with_capacity(nc.min(32)); for _ in 0..nc { cs.push((get_uvar(b, off)? as usize, get_uvar(b, off)? as usize)); } Expr::Lam { arity, frame_size: fs, captures: cs, body: Arc::new(dv(b, off)?) } }
        15 => { if *off >= b.len() { return Err("trunc op".into()); } let op = OpId::from_u8(b[*off])?; *off += 1; Expr::Op(op, dv(b, off)?) }
        16 => Expr::LocalCall(get_str(b, off)?, dv(b, off)?),
        _ => return Err(format!("bad bc tag {tag}")),
    })
}
pub fn k12_kind_name(k: u8) -> &'static str {
    match k { 1=>"CELL", 2=>"DATA", 3=>"DOC", 4=>"CODE", 5=>"WASM", 6=>"BIN", 7=>"IMG", 8=>"AUD", 9=>"VID", 10=>"MESH", 11=>"WEIGHT", 12=>"BUNDLE", _=>"UNKNOWN" }
}
pub fn k12_kind_for(name: &str, raw: &[u8]) -> (u8, &'static str, &'static str, u8) {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if raw.starts_with(b"\0asm") || ext == "wasm" { return (5, "WASM", "application/wasm", 3); }
    if raw.starts_with(b"\x7fELF") || raw.starts_with(b"MZ") || matches!(ext.as_str(), "bin"|"elf"|"exe"|"so"|"dylib") { return (6, "BIN", "application/octet-stream", 3); }
    if raw.starts_with(b"\x89PNG") || raw.starts_with(b"\xff\xd8") || matches!(ext.as_str(), "png"|"jpg"|"jpeg"|"svg"|"gif") { return (7, "IMG", "image/png", 9); }
    if matches!(ext.as_str(), "k12g"|"cell") || raw.starts_with(b"(grid ") { return (1, "CELL", "application/x-k12-cell", 3); }
    match ext.as_str() {
        "json"|"jsonl"|"csv"|"toml"|"yml"|"yaml" => (2, "DATA", "application/json", 8),
        "md"|"txt"|"pdf"|"html"|"xml" => (3, "DOC", "text/markdown", 7),
        "rs"|"js"|"ts"|"css"|"ptx"|"msl"|"wgsl"|"sql" => (4, "CODE", "text/plain", 3),
        "wav"|"mp3"|"ogg"|"flac"|"m4a" => (8, "AUD", "audio/wav", 9),
        "mp4"|"mov"|"webm"|"mkv" => (9, "VID", "video/mp4", 9),
        "obj"|"stl"|"glb"|"gltf" => (10, "MESH", "model/gltf-binary", 9),
        "gguf"|"onnx"|"safetensors"|"q4" => (11, "WEIGHT", "application/octet-stream", 8),
        "k12" => (12, "BUNDLE", "application/x-k12-bundle", 12),
        _ => (6, "BIN", "application/octet-stream", 3),
    }
}
pub fn k12_pack_bytes(raw: &[u8], kind: u8, sphere: u8, meta_json: &str) -> Vec<u8> {
    let comp = GridFabric::lz4_pack(raw);
    let mb = meta_json.as_bytes();
    let mut o = Vec::with_capacity(60 + mb.len() + comp.len());
    o.extend_from_slice(b"K12\0"); o.push(1); o.push(1); o.push(kind.clamp(1, 12)); o.push(sphere.clamp(1, 12));
    o.extend_from_slice(&(raw.len() as u64).to_le_bytes()); o.extend_from_slice(&(comp.len() as u64).to_le_bytes());
    o.extend_from_slice(&(mb.len() as u32).to_le_bytes()); o.extend_from_slice(&sha256_bytes(raw));
    o.extend_from_slice(mb); o.extend_from_slice(&comp); o
}
pub fn k12_unpack_bytes(buf: &[u8]) -> Result<(u8, u8, String, [u8; 32], Vec<u8>), String> {
    if buf.len() < 60 || &buf[0..4] != b"K12\0" { return Err("bad_k12_magic".into()); }
    let (ver, flags, kind, sphere) = (buf[4], buf[5], buf[6], buf[7]);
    if ver != 1 || !(1..=12).contains(&kind) { return Err("bad_k12_header".into()); }
    let raw_len = u64::from_le_bytes(buf[8..16].try_into().unwrap()) as usize;
    let pay_len = u64::from_le_bytes(buf[16..24].try_into().unwrap()) as usize;
    let meta_len = u32::from_le_bytes(buf[24..28].try_into().unwrap()) as usize;
    let hdr_sha: [u8; 32] = buf[28..60].try_into().unwrap();
    if 60 + meta_len + pay_len > buf.len() { return Err("trunc_k12".into()); }
    let meta = String::from_utf8_lossy(&buf[60..60+meta_len]).to_string();
    let pay = &buf[60+meta_len..60+meta_len+pay_len];
    let raw = if flags & 1 != 0 { GridFabric::lz4_unpack(pay, raw_len)? } else { pay.to_vec() };
    if sha256_bytes(&raw) != hdr_sha { return Err("k12_sha256_mismatch".into()); }
    Ok((kind, sphere, meta, hdr_sha, raw))
}
