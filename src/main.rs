//! K12 Pure-Grid Microkernel (`k12_pure` v2) — ZERO domain logic, ZERO external crates.
//!
//! Slot-indexed compiled S-expression VM + `K12F v2` binary state persistence.
//! Opens ONE unified cold storage file (`k12_cold.k12f`) holding the deduplicated
//! `LX12` lexicons, every executable `<= 12,288 B` grid capsule (`D1..D12`), and
//! binary snapshots of live grid state (`NN12` weights, `CL12` facts, `TK12` voice).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const GRID_MAX_BYTES: usize = 12_288;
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

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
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

fn sha256_hex(s: &str) -> String {
    let mut out = String::with_capacity(64);
    for b in sha256_bytes(s.as_bytes()) { out.push_str(&format!("{b:02x}")); }
    out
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
struct UnifiedLexicon {
    words: Vec<String>,
    index: HashMap<String, u32>,
    total_refs: usize,
    raw_bytes: usize,
}

impl UnifiedLexicon {
    fn intern(&mut self, w: &str) -> u32 {
        self.total_refs += 1;
        self.raw_bytes += w.len();
        if let Some(&id) = self.index.get(w) { return id; }
        let id = self.words.len() as u32;
        self.index.insert(w.to_string(), id);
        self.words.push(w.to_string());
        id
    }
    fn word(&self, id: u32) -> &str { self.words.get(id as usize).map(|s| s.as_str()).unwrap_or("") }
    fn stats_val(&self) -> GridVal {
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
        GridVal::Map(m)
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
enum GridVal {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<GridVal>),
    Map(BTreeMap<String, GridVal>),
    Closure { arity: usize, frame_size: usize, captured: Vec<(usize, GridVal)>, body: Vec<Expr>, grid_id: String },
}

impl GridVal {
    fn as_f64(&self) -> f64 {
        match self {
            GridVal::Int(i) => *i as f64,
            GridVal::Float(f) => *f,
            GridVal::Bool(b) => if *b { 1.0 } else { 0.0 },
            GridVal::Str(s) => s.trim().parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        }
    }
    fn as_i64(&self) -> i64 {
        match self {
            GridVal::Int(i) => *i,
            GridVal::Float(f) => *f as i64,
            GridVal::Bool(b) => if *b { 1 } else { 0 },
            GridVal::Str(s) => s.trim().parse::<i64>().unwrap_or(0),
            _ => 0,
        }
    }
    fn as_bool(&self) -> bool {
        match self {
            GridVal::Null => false,
            GridVal::Bool(b) => *b,
            GridVal::Int(i) => *i != 0,
            GridVal::Float(f) => *f != 0.0 && !f.is_nan(),
            GridVal::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    fn as_str_owned(&self) -> String {
        match self {
            GridVal::Str(s) => s.clone(),
            GridVal::Int(i) => i.to_string(),
            GridVal::Float(f) => if (f - f.round()).abs() < 1e-12 && f.abs() < 1e15 { format!("{}", f.round() as i64) } else { f.to_string() },
            GridVal::Bool(b) => if *b { "true".into() } else { "false".into() },
            GridVal::Null => "null".into(),
            _ => self.to_json(),
        }
    }
    fn deep_eq(&self, other: &GridVal) -> bool {
        match (self, other) {
            (GridVal::Null, GridVal::Null) => true,
            (GridVal::Bool(a), GridVal::Bool(b)) => a == b,
            (GridVal::Int(a), GridVal::Int(b)) => a == b,
            (GridVal::Float(a), GridVal::Float(b)) => (a - b).abs() < 1e-9,
            (GridVal::Int(a), GridVal::Float(b)) | (GridVal::Float(b), GridVal::Int(a)) => ((*a as f64) - b).abs() < 1e-9,
            (GridVal::Str(a), GridVal::Str(b)) => a == b,
            (GridVal::List(a), GridVal::List(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.deep_eq(y)),
            (GridVal::Map(a), GridVal::Map(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).map(|ov| v.deep_eq(ov)).unwrap_or(false)),
            _ => false,
        }
    }
    fn to_json(&self) -> String {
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
            GridVal::Closure { .. } => "\"<closure>\"".into(),
        }
    }
}

fn encode_val(v: &GridVal, out: &mut Vec<u8>) {
    match v {
        GridVal::Null | GridVal::Closure { .. } => out.push(0),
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
            for x in xs { encode_val(x, out); }
        }
        GridVal::Map(m) => {
            out.push(6);
            out.extend_from_slice(&(m.len() as u32).to_le_bytes());
            for (k, val) in m {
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
            Ok(GridVal::List(xs))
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
            Ok(GridVal::Map(m))
        }
        t => Err(format!("unknown binary val tag {t}")),
    }
}

fn json_quote(s: &str) -> String {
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

fn json_parse(s: &str) -> Result<GridVal, String> {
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
                    if self.b.get(self.i) == Some(&b'}') { self.i += 1; return Ok(GridVal::Map(m)); }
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
                            Some(&b'}') => { self.i += 1; return Ok(GridVal::Map(m)); }
                            _ => return Err("expected ',' or '}'".into()),
                        }
                    }
                }
                b'[' => {
                    self.i += 1;
                    let mut xs = Vec::new();
                    self.ws();
                    if self.b.get(self.i) == Some(&b']') { self.i += 1; return Ok(GridVal::List(xs)); }
                    loop {
                        xs.push(self.parse_val(depth + 1)?);
                        self.ws();
                        match self.b.get(self.i) {
                            Some(&b',') => self.i += 1,
                            Some(&b']') => { self.i += 1; return Ok(GridVal::List(xs)); }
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
                } else {
                    let rest = std::str::from_utf8(&self.b[self.i..]).map_err(|_| "utf8 err")?;
                    let ch = rest.chars().next().ok_or("eof")?;
                    out.push(ch); self.i += ch.len_utf8();
                }
            }
            Err("unterminated json string".into())
        }
    }
    P { b: s.as_bytes(), i: 0 }.parse_val(0)
}

#[derive(Clone, Debug)]
enum Sexp { Sym(String), Str(String), Int(i64), Float(f64), Bool(bool), Null, List(Vec<Sexp>) }

fn parse_sexp(src: &str) -> Result<Vec<Sexp>, String> {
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

#[derive(Clone, Copy, Debug)]
enum OpId {
    List, MapOf, Add, Sub, Mul, Div, Rem, Pow, Sqrt, Abs, Min, Max, Clamp, Floor, Round,
    Sin, Cos, Exp, Log, Tanh, PhiFold, Vec12, Cosine, Dot, Matvec, MatvecT, VecAxpy, VecMul, OuterAdd,
    Eq, Ne, Lt, Le, Gt, Ge, Not, Len, Get, Set, Has, Keys, Vals, Push, Concat, Slice, SortBy,
    Map, Filter, Fold, Any, All, Contains, IndexOf, LastIndexOf, ExtractNums, EvalArith,
    Lower, Upper, Trim, Split, Join, StartsWith, Replace, Chars, CharCode, FromCharCode, Range,
    NowSecs, Str, Num, JsonParse, JsonStr, Sha256, Intern, Word, WordId, LexiconStats,
    CallGrid, GridData, GridSetData, GridMapGet, GridMapPut, GridMapPut2, GridSave, GridIds, GridMeta, GridSrc, GridDefine, TryGridDefine, GridDelete, HttpFetch,
}

impl OpId {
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
            "http-fetch" => Self::HttpFetch,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
enum Expr {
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
    Lam { arity: usize, frame_size: usize, captures: Vec<(usize, usize)>, body: Vec<Expr> },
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
                    Expr::Lam { arity, frame_size: sc.next_slot, captures: sc.captures, body }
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

#[derive(Clone, Debug)]
struct CompiledFn { arity: usize, frame_size: usize, body: Vec<Expr> }

#[derive(Clone, Debug)]
struct CompiledExpr { frame_size: usize, expr: Expr }

#[derive(Clone, Debug)]
struct GridCapsule {
    id: String, sphere: u8, conduits: Vec<String>, src: String, bytes: usize, sha256: String,
    data: BTreeMap<String, GridVal>, fns: BTreeMap<String, CompiledFn>, tests: Vec<(String, CompiledExpr)>, raw_tokens: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct GridFabric {
    grids: BTreeMap<String, GridCapsule>,
    lexicon: UnifiedLexicon,
    word_lexicon: UnifiedLexicon,
    cold_path: Option<PathBuf>,
    last_sig: Option<(SystemTime, u64)>,
}

fn file_sig(path: &Path) -> Option<(SystemTime, u64)> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok().map(|t| (t, m.len())))
}

#[derive(Clone, Debug)]
struct VerifyReport { ok: bool, grids: usize, passed: usize, failed: usize, raw_total_bytes: usize, max_capsule_bytes: usize, failures: Vec<String> }

impl GridFabric {
    fn load_dir(&mut self, dir: &Path) -> Result<usize, String> {
        let mut files: Vec<PathBuf> = fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("k12g")).collect();
        files.sort();
        for f in &files {
            let src = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
            self.register_source_opts(&src, None, None, true)?;
        }
        Ok(files.len())
    }

    fn register_source_opts(&mut self, src: &str, forced_id: Option<&str>, forced_sphere: Option<u8>, eval_data: bool) -> Result<String, String> {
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
        let mut sphere = forced_sphere.unwrap_or(1);
        let mut conduits = Vec::new();
        let mut data_exprs = Vec::new();
        let mut fns = BTreeMap::new();
        let mut tests = Vec::new();
        for item in &gform[2..] {
            if let Sexp::List(p) = item {
                if let Some(Sexp::Sym(h)) = p.first() {
                    match h.as_str() {
                        "sphere" => if let Some(Sexp::Int(v)) = p.get(1) { sphere = (*v).clamp(1, 12) as u8; },
                        "conduits" => for c in &p[1..] { if let Sexp::Str(s) | Sexp::Sym(s) = c { conduits.push(s.clone()); } },
                        "data" => if let (Some(Sexp::Str(k) | Sexp::Sym(k)), Some(e)) = (p.get(1), p.get(2)) {
                            let (fs, mut body) = compile_body(&[], std::slice::from_ref(e))?;
                            data_exprs.push((k.clone(), CompiledExpr { frame_size: fs, expr: body.pop().unwrap_or(Expr::Null) }));
                        },
                        "fn" => if let (Some(Sexp::Sym(n)), Some(Sexp::List(ps))) = (p.get(1), p.get(2)) {
                            let params: Vec<String> = ps.iter().filter_map(|x| if let Sexp::Sym(s) = x { Some(s.clone()) } else { None }).collect();
                            let arity = params.len();
                            let (frame_size, body) = compile_body(&params, &p[3..])?;
                            fns.insert(n.clone(), CompiledFn { arity, frame_size, body });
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
        let capsule = GridCapsule {
            id: id.clone(), sphere, conduits, src: src.to_string(), bytes: raw_bytes, sha256: sha256_hex(src),
            data: BTreeMap::new(), fns, tests, raw_tokens: tokenize_lossless(src),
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
        let toks = self.grids.get(&id).map(|g| g.raw_tokens.clone()).unwrap_or_default();
        for t in toks { self.lexicon.intern(&t); }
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
            GridVal::List(xs) => for x in xs { self.index_words(x); },
            GridVal::Map(m) => for (k, val) in m { self.word_lexicon.intern(k); self.index_words(val); },
            _ => {}
        }
    }

    fn call_grid(&mut self, gid: &str, fname: &str, args: &[GridVal]) -> Result<GridVal, String> {
        self.call_depth(gid, fname, args, 0)
    }

    fn call_depth(&mut self, gid: &str, fname: &str, args: &[GridVal], depth: usize) -> Result<GridVal, String> {
        if depth > 256 { return Err("max recursion".into()); }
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

    fn call_closure(&mut self, cl: &GridVal, args: &[GridVal], depth: usize) -> Result<GridVal, String> {
        if let GridVal::Closure { arity, frame_size, captured, body, grid_id } = cl {
            let mut frame = vec![GridVal::Null; (*frame_size).max(*arity)];
            for i in 0..*arity {
                if let Some(v) = args.get(i) { frame[i] = v.clone(); }
            }
            for (slot, val) in captured {
                if *slot < frame.len() { frame[*slot] = val.clone(); }
            }
            let mut res = GridVal::Null;
            for expr in body { res = self.eval_expr(expr, &mut frame, grid_id, depth + 1)?; }
            Ok(res)
        } else { Err("expected closure".into()) }
    }

    fn eval_expr(&mut self, expr: &Expr, slots: &mut [GridVal], cur: &str, depth: usize) -> Result<GridVal, String> {
        if depth > 256 { return Err("max recursion".into()); }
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
                Ok(GridVal::Closure { arity: *arity, frame_size: *frame_size, captured, body: body.clone(), grid_id: cur.to_string() })
            }
            Expr::Op(op, arg_exprs) => {
                let mut args = Vec::with_capacity(arg_exprs.len());
                for it in arg_exprs { args.push(self.eval_expr(it, slots, cur, depth + 1)?); }
                self.apply_op(*op, &args, depth + 1)
            }
            Expr::LocalCall(name, arg_exprs) => {
                let mut args = Vec::with_capacity(arg_exprs.len());
                for it in arg_exprs { args.push(self.eval_expr(it, slots, cur, depth + 1)?); }
                if self.grids.get(cur).map(|gr| gr.fns.contains_key(name)).unwrap_or(false) {
                    self.call_depth(cur, name, &args, depth + 1)
                } else {
                    Err(format!("unknown op '{name}' in '{cur}'"))
                }
            }
        }
    }

    fn apply_op(&mut self, op: OpId, a: &[GridVal], depth: usize) -> Result<GridVal, String> {
        let g = |i: usize| a.get(i).cloned().unwrap_or(GridVal::Null);
        match op {
            OpId::List => Ok(GridVal::List(a.to_vec())),
            OpId::MapOf => {
                let mut m = BTreeMap::new();
                let mut i = 0;
                while i + 1 < a.len() { m.insert(a[i].as_str_owned(), a[i+1].clone()); i += 2; }
                Ok(GridVal::Map(m))
            }
            OpId::Add => if a.iter().all(|v| matches!(v, GridVal::Int(_))) { Ok(GridVal::Int(a.iter().map(|v| v.as_i64()).sum())) } else { Ok(GridVal::Float(a.iter().map(|v| v.as_f64()).sum())) },
            OpId::Sub => if a.len() == 1 { match &a[0] { GridVal::Int(i) => Ok(GridVal::Int(-i)), o => Ok(GridVal::Float(-o.as_f64())) } }
                else if matches!((a.first(), a.get(1)), (Some(GridVal::Int(_)), Some(GridVal::Int(_)))) { Ok(GridVal::Int(a[0].as_i64() - a[1].as_i64())) }
                else { Ok(GridVal::Float(g(0).as_f64() - g(1).as_f64())) },
            OpId::Mul => if a.iter().all(|v| matches!(v, GridVal::Int(_))) { Ok(GridVal::Int(a.iter().map(|v| v.as_i64()).product())) } else { Ok(GridVal::Float(a.iter().map(|v| v.as_f64()).product())) },
            OpId::Div => { let d = g(1).as_f64(); Ok(GridVal::Float(if d.abs() < 1e-18 { 0.0 } else { g(0).as_f64() / d })) }
            OpId::Rem => { let d = g(1).as_i64(); Ok(GridVal::Int(if d == 0 { 0 } else { g(0).as_i64().rem_euclid(d) })) }
            OpId::Pow => Ok(GridVal::Float(g(0).as_f64().powf(g(1).as_f64()))),
            OpId::Sqrt => Ok(GridVal::Float(g(0).as_f64().max(0.0).sqrt())),
            OpId::Abs => match &g(0) { GridVal::Int(i) => Ok(GridVal::Int(i.abs())), o => Ok(GridVal::Float(o.as_f64().abs())) },
            OpId::Min => Ok(if g(0).as_f64() <= g(1).as_f64() { g(0) } else { g(1) }),
            OpId::Max => Ok(if g(0).as_f64() >= g(1).as_f64() { g(0) } else { g(1) }),
            OpId::Clamp => {
                let c = g(0).as_f64().max(g(1).as_f64()).min(g(2).as_f64());
                Ok(if (c - c.round()).abs() < 1e-12 { GridVal::Int(c.round() as i64) } else { GridVal::Float(c) })
            }
            OpId::Floor => Ok(GridVal::Int(g(0).as_f64().floor() as i64)),
            OpId::Round => Ok(GridVal::Int(g(0).as_f64().round() as i64)),
            OpId::Sin => Ok(GridVal::Float(g(0).as_f64().sin())),
            OpId::Cos => Ok(GridVal::Float(g(0).as_f64().cos())),
            OpId::Exp => Ok(GridVal::Float(g(0).as_f64().clamp(-80.0, 80.0).exp())),
            OpId::Log => Ok(GridVal::Float(g(0).as_f64().max(1e-12).ln())),
            OpId::Tanh => Ok(GridVal::Float(g(0).as_f64().tanh())),
            OpId::PhiFold => Ok(GridVal::Float(g(0).as_f64() / PHI + g(1).as_f64() * (1.0 - 1.0 / PHI))),
            OpId::Vec12 => Ok(GridVal::List(vec12(&g(0).as_str_owned()))),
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
                Ok(GridVal::List(out))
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
                Ok(GridVal::List(out.into_iter().map(GridVal::Float).collect()))
            }
            OpId::VecAxpy => {
                let alpha = g(0).as_f64();
                let y = match a.get(1) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let beta = g(2).as_f64();
                let x = match a.get(3) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let n = y.len().max(x.len());
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    let yi = y.get(i).map(|v| v.as_f64()).unwrap_or(0.0);
                    let xi = x.get(i).map(|v| v.as_f64()).unwrap_or(0.0);
                    out.push(GridVal::Float(alpha * yi + beta * xi));
                }
                Ok(GridVal::List(out))
            }
            OpId::VecMul => {
                let x = match a.first() { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let y = match a.get(1) { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let n = x.len().min(y.len());
                let mut out = Vec::with_capacity(n);
                for i in 0..n { out.push(GridVal::Float(x[i].as_f64() * y[i].as_f64())); }
                Ok(GridVal::List(out))
            }
            OpId::OuterAdd => {
                let m = match a.first() { Some(GridVal::List(l)) => l.as_slice(), _ => &[] };
                let decay = g(1).as_f64();
                let lr = g(2).as_f64();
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
                    out.push(GridVal::List(nrow));
                }
                Ok(GridVal::List(out))
            }
            OpId::Eq => Ok(GridVal::Bool(g(0).deep_eq(&g(1)))),
            OpId::Ne => Ok(GridVal::Bool(!g(0).deep_eq(&g(1)))),
            OpId::Lt => Ok(GridVal::Bool(g(0).as_f64() < g(1).as_f64())),
            OpId::Le => Ok(GridVal::Bool(g(0).as_f64() <= g(1).as_f64())),
            OpId::Gt => Ok(GridVal::Bool(g(0).as_f64() > g(1).as_f64())),
            OpId::Ge => Ok(GridVal::Bool(g(0).as_f64() >= g(1).as_f64())),
            OpId::Not => Ok(GridVal::Bool(!g(0).as_bool())),
            OpId::Len => Ok(GridVal::Int(match g(0) { GridVal::Str(s) => s.len() as i64, GridVal::List(l) => l.len() as i64, GridVal::Map(m) => m.len() as i64, _ => 0 })),
            OpId::Get => match (&g(0), &g(1)) {
                (GridVal::List(xs), GridVal::Int(i)) => Ok(if *i >= 0 { xs.get(*i as usize).cloned().unwrap_or(GridVal::Null) } else { GridVal::Null }),
                (GridVal::Map(m), k) => Ok(m.get(&k.as_str_owned()).cloned().unwrap_or(GridVal::Null)),
                _ => Ok(GridVal::Null),
            },
            OpId::Set => match g(0) {
                GridVal::List(mut xs) => { let i = g(1).as_i64() as usize; if i < xs.len() { xs[i] = g(2); } Ok(GridVal::List(xs)) }
                GridVal::Map(mut m) => { m.insert(g(1).as_str_owned(), g(2)); Ok(GridVal::Map(m)) }
                o => Ok(o),
            },
            OpId::Has => match &g(0) { GridVal::Map(m) => Ok(GridVal::Bool(m.contains_key(&g(1).as_str_owned()))), _ => Ok(GridVal::Bool(false)) },
            OpId::Keys => match &g(0) { GridVal::Map(m) => Ok(GridVal::List(m.keys().cloned().map(GridVal::Str).collect())), _ => Ok(GridVal::List(Vec::new())) },
            OpId::Vals => match &g(0) { GridVal::Map(m) => Ok(GridVal::List(m.values().cloned().collect())), _ => Ok(GridVal::List(Vec::new())) },
            OpId::Push => match g(0) { GridVal::List(mut xs) => { xs.push(g(1)); Ok(GridVal::List(xs)) } _ => Ok(GridVal::List(vec![g(1)])) },
            OpId::Concat => if !a.is_empty() && a.iter().all(|v| matches!(v, GridVal::List(_))) {
                let mut out = Vec::new();
                for v in a { if let GridVal::List(xs) = v { out.extend(xs.iter().cloned()); } }
                Ok(GridVal::List(out))
            } else {
                let mut s = String::new();
                for v in a { s.push_str(&v.as_str_owned()); }
                Ok(GridVal::Str(s))
            },
            OpId::Slice => {
                let s = g(1).as_i64().max(0) as usize;
                let e_opt = a.get(2).map(|v| v.as_i64().max(0) as usize);
                match g(0) {
                    GridVal::List(xs) => { let e = e_opt.unwrap_or(xs.len()).min(xs.len()); Ok(GridVal::List(xs[s.min(e)..e].to_vec())) }
                    GridVal::Str(st) => { let cs: Vec<char> = st.chars().collect(); let e = e_opt.unwrap_or(cs.len()).min(cs.len()); Ok(GridVal::Str(cs[s.min(e)..e].iter().collect())) }
                    o => Ok(o),
                }
            }
            OpId::SortBy => {
                let key = g(1).as_str_owned(); let desc = g(2).as_bool();
                let mut xs = match g(0) { GridVal::List(l) => l, _ => Vec::new() };
                xs.sort_by(|x, y| {
                    let vx = match x { GridVal::Map(m) => m.get(&key).map(|v| v.as_f64()).unwrap_or(0.0), _ => 0.0 };
                    let vy = match y { GridVal::Map(m) => m.get(&key).map(|v| v.as_f64()).unwrap_or(0.0), _ => 0.0 };
                    let o = vx.partial_cmp(&vy).unwrap_or(std::cmp::Ordering::Equal);
                    if desc { o.reverse() } else { o }
                });
                Ok(GridVal::List(xs))
            }
            OpId::Map => {
                let xs = match g(0) { GridVal::List(l) => l, _ => Vec::new() };
                let cl = g(1); let mut out = Vec::with_capacity(xs.len());
                for x in xs { out.push(self.call_closure(&cl, &[x], depth)?); }
                Ok(GridVal::List(out))
            }
            OpId::Filter => {
                let xs = match g(0) { GridVal::List(l) => l, _ => Vec::new() };
                let cl = g(1); let mut out = Vec::new();
                for x in xs { if self.call_closure(&cl, &[x.clone()], depth)?.as_bool() { out.push(x); } }
                Ok(GridVal::List(out))
            }
            OpId::Fold => {
                let xs = match g(0) { GridVal::List(l) => l, _ => Vec::new() };
                let mut acc = g(1); let cl = g(2);
                for x in xs { acc = self.call_closure(&cl, &[acc, x], depth)?; }
                Ok(acc)
            }
            OpId::Any => {
                let xs = match g(0) { GridVal::List(l) => l, _ => Vec::new() };
                let cl = g(1);
                for x in xs { if self.call_closure(&cl, &[x], depth)?.as_bool() { return Ok(GridVal::Bool(true)); } }
                Ok(GridVal::Bool(false))
            }
            OpId::All => {
                let xs = match g(0) { GridVal::List(l) => l, _ => Vec::new() };
                let cl = g(1);
                for x in xs { if !self.call_closure(&cl, &[x], depth)?.as_bool() { return Ok(GridVal::Bool(false)); } }
                Ok(GridVal::Bool(true))
            }
            OpId::Contains => Ok(GridVal::Bool(g(0).as_str_owned().contains(&g(1).as_str_owned()))),
            OpId::IndexOf => {
                let hay = g(0).as_str_owned(); let nd = g(1).as_str_owned();
                Ok(GridVal::Int(hay.find(&nd).map(|b| hay[..b].chars().count() as i64).unwrap_or(-1)))
            }
            OpId::LastIndexOf => {
                let hay = g(0).as_str_owned(); let nd = g(1).as_str_owned();
                Ok(GridVal::Int(hay.rfind(&nd).map(|b| hay[..b].chars().count() as i64).unwrap_or(-1)))
            }
            OpId::ExtractNums => Ok(GridVal::List(extract_nums(&g(0).as_str_owned()))),
            OpId::EvalArith => Ok(match eval_arith(&g(0).as_str_owned()) {
                Some(f) if f.is_finite() => {
                    if (f - f.round()).abs() < 1e-12 && f.abs() < 1e15 { GridVal::Int(f.round() as i64) } else { GridVal::Float(f) }
                }
                _ => GridVal::Null,
            }),
            OpId::Lower => Ok(GridVal::Str(g(0).as_str_owned().to_lowercase())),
            OpId::Upper => Ok(GridVal::Str(g(0).as_str_owned().to_uppercase())),
            OpId::Trim => Ok(GridVal::Str(g(0).as_str_owned().trim().to_string())),
            OpId::Split => Ok(GridVal::List(g(0).as_str_owned().split(&g(1).as_str_owned()).map(|p| GridVal::Str(p.to_string())).collect())),
            OpId::Join => {
                let xs = match g(0) { GridVal::List(l) => l, _ => Vec::new() };
                Ok(GridVal::Str(xs.iter().map(|v| v.as_str_owned()).collect::<Vec<_>>().join(&g(1).as_str_owned())))
            }
            OpId::StartsWith => Ok(GridVal::Bool(g(0).as_str_owned().starts_with(&g(1).as_str_owned()))),
            OpId::Replace => Ok(GridVal::Str(g(0).as_str_owned().replace(&g(1).as_str_owned(), &g(2).as_str_owned()))),
            OpId::Chars => Ok(GridVal::List(g(0).as_str_owned().chars().map(|c| GridVal::Str(c.to_string())).collect())),
            OpId::CharCode => Ok(GridVal::Int(g(0).as_str_owned().chars().next().map(|c| c as u32 as i64).unwrap_or(0))),
            OpId::FromCharCode => Ok(GridVal::Str(char::from_u32(g(0).as_i64().max(0) as u32).map(|c| c.to_string()).unwrap_or_default())),
            OpId::Range => {
                let s = g(0).as_i64(); let e = g(1).as_i64();
                let count = (e - s).clamp(0, 4096) as usize;
                Ok(GridVal::List((0..count).map(|k| GridVal::Int(s + k as i64)).collect()))
            }
            OpId::NowSecs => Ok(GridVal::Int(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0))),
            OpId::Str => Ok(GridVal::Str(g(0).as_str_owned())),
            OpId::Num => {
                let s = g(0).as_str_owned(); let f = s.trim().parse::<f64>().unwrap_or(0.0);
                Ok(if (f - f.round()).abs() < 1e-12 && !s.contains('.') { GridVal::Int(f.round() as i64) } else { GridVal::Float(f) })
            }
            OpId::JsonParse => json_parse(&g(0).as_str_owned()),
            OpId::JsonStr => Ok(GridVal::Str(g(0).to_json())),
            OpId::Sha256 => Ok(GridVal::Str(sha256_hex(&g(0).as_str_owned()))),
            OpId::Intern => Ok(GridVal::Int(self.word_lexicon.intern(&g(0).as_str_owned()) as i64)),
            OpId::Word => Ok(GridVal::Str(self.word_lexicon.word(g(0).as_i64() as u32).to_string())),
            OpId::WordId => Ok(match self.word_lexicon.index.get(&g(0).as_str_owned()) {
                Some(&id) => GridVal::Int(id as i64),
                None => GridVal::Int(-1),
            }),
            OpId::LexiconStats => Ok(self.word_lexicon.stats_val()),
            OpId::CallGrid => {
                let gid = g(0).as_str_owned(); let fname = g(1).as_str_owned();
                self.call_depth(&gid, &fname, if a.len() > 2 { &a[2..] } else { &[] }, depth + 1)
            }
            OpId::GridData => Ok(self.grids.get(&g(0).as_str_owned()).and_then(|gr| gr.data.get(&g(1).as_str_owned())).cloned().unwrap_or(GridVal::Null)),
            OpId::GridSetData => {
                let gid = g(0).as_str_owned(); let k = g(1).as_str_owned(); let v = g(2);
                self.index_words(&v);
                self.grids.get_mut(&gid).ok_or_else(|| format!("unknown grid {gid}"))?.data.insert(k, v);
                Ok(GridVal::Bool(true))
            }
            OpId::GridMapGet => {
                let gid = g(0).as_str_owned(); let dk = g(1).as_str_owned(); let mk = g(2).as_str_owned();
                Ok(self.grids.get(&gid).and_then(|gr| gr.data.get(&dk)).and_then(|v| {
                    if let GridVal::Map(m) = v { m.get(&mk).cloned() } else { None }
                }).unwrap_or(GridVal::Null))
            }
            OpId::GridMapPut => {
                let gid = g(0).as_str_owned(); let dk = g(1).as_str_owned(); let mk = g(2).as_str_owned(); let val = g(3);
                self.index_words(&val);
                let gr = self.grids.get_mut(&gid).ok_or_else(|| format!("unknown grid {gid}"))?;
                let slot = gr.data.entry(dk).or_insert_with(|| GridVal::Map(BTreeMap::new()));
                if let GridVal::Map(m) = slot { m.insert(mk, val); }
                else { let mut m = BTreeMap::new(); m.insert(mk, val); *slot = GridVal::Map(m); }
                Ok(GridVal::Bool(true))
            }
            OpId::GridMapPut2 => {
                let gid = g(0).as_str_owned(); let dk = g(1).as_str_owned();
                let k1 = g(2).as_str_owned(); let k2 = g(3).as_str_owned(); let val = g(4);
                let gr = self.grids.get_mut(&gid).ok_or_else(|| format!("unknown grid {gid}"))?;
                let slot = gr.data.entry(dk).or_insert_with(|| GridVal::Map(BTreeMap::new()));
                if !matches!(slot, GridVal::Map(_)) { *slot = GridVal::Map(BTreeMap::new()); }
                if let GridVal::Map(outer) = slot {
                    let inner = outer.entry(k1).or_insert_with(|| GridVal::Map(BTreeMap::new()));
                    if !matches!(inner, GridVal::Map(_)) { *inner = GridVal::Map(BTreeMap::new()); }
                    if let GridVal::Map(im) = inner { im.insert(k2, val); }
                }
                Ok(GridVal::Bool(true))
            }
            OpId::GridSave => {
                if let Some(p) = self.cold_path.clone() {
                    self.save_cold(&p)?;
                    Ok(GridVal::Bool(true))
                } else {
                    Ok(GridVal::Bool(false))
                }
            }
            OpId::GridIds => Ok(GridVal::List(self.grids.keys().cloned().map(GridVal::Str).collect())),
            OpId::GridMeta => {
                let Some(gr) = self.grids.get(&g(0).as_str_owned()) else { return Ok(GridVal::Null); };
                let mut m = BTreeMap::new();
                m.insert("id".into(), GridVal::Str(gr.id.clone()));
                m.insert("sphere".into(), GridVal::Int(gr.sphere as i64));
                m.insert("bytes".into(), GridVal::Int(gr.bytes as i64));
                m.insert("sha256".into(), GridVal::Str(gr.sha256.clone()));
                m.insert("conduits".into(), GridVal::List(gr.conduits.iter().cloned().map(GridVal::Str).collect()));
                m.insert("fns".into(), GridVal::List(gr.fns.keys().cloned().map(GridVal::Str).collect()));
                m.insert("data_keys".into(), GridVal::List(gr.data.keys().cloned().map(GridVal::Str).collect()));
                Ok(GridVal::Map(m))
            }
            OpId::GridSrc => Ok(self.grids.get(&g(0).as_str_owned()).map(|gr| GridVal::Str(gr.src.clone())).unwrap_or(GridVal::Null)),
            OpId::GridDefine => self.define_grid_atomic(&g(0).as_str_owned(), g(1).as_i64().clamp(1, 12) as u8, &g(2).as_str_owned()),
            OpId::TryGridDefine => match self.define_grid_atomic(&g(0).as_str_owned(), g(1).as_i64().clamp(1, 12) as u8, &g(2).as_str_owned()) {
                Ok(v) => Ok(v),
                Err(e) => {
                    let mut m = BTreeMap::new();
                    m.insert("ok".into(), GridVal::Bool(false));
                    m.insert("error".into(), GridVal::Str(e));
                    Ok(GridVal::Map(m))
                }
            },
            OpId::GridDelete => {
                let gid = g(0).as_str_owned();
                let mut m = BTreeMap::new();
                if self.grids.remove(&gid).is_some() {
                    if let Some(ref p) = self.cold_path.clone() { self.save_cold(p)?; }
                    m.insert("ok".into(), GridVal::Bool(true));
                    m.insert("deleted".into(), GridVal::Str(gid));
                } else {
                    m.insert("ok".into(), GridVal::Bool(false));
                    m.insert("error".into(), GridVal::Str(format!("grid not found: {gid}")));
                }
                Ok(GridVal::Map(m))
            }
            OpId::HttpFetch => {
                let url = g(0).as_str_owned();
                let post = a.get(1).and_then(|v| match v {
                    GridVal::Null => None,
                    o => Some(o.as_str_owned()),
                });
                Ok(host_http_fetch(&url, post.as_deref(), Some(self)))
            }
        }
    }

    fn define_grid_atomic(&mut self, gid: &str, sp: u8, src: &str) -> Result<GridVal, String> {
        let prev = self.grids.get(gid).cloned();
        self.register_source_opts(src, Some(gid), Some(sp), true)?;
        let tests = self.grids.get(gid).map(|gr| gr.tests.clone()).unwrap_or_default();
        for (tname, ce) in tests {
            let mut frame = vec![GridVal::Null; ce.frame_size];
            let ok = self.eval_expr(&ce.expr, &mut frame, gid, 0).map(|v| v.as_bool()).unwrap_or(false);
            if !ok {
                if let Some(p) = prev { self.grids.insert(gid.to_string(), p); } else { self.grids.remove(gid); }
                return Err(format!("grid-define rollback: {gid}::{tname} failed"));
            }
        }
        if let Some(ref p) = self.cold_path.clone() { self.save_cold(p)?; }
        let mut m = BTreeMap::new();
        m.insert("ok".into(), GridVal::Bool(true));
        m.insert("grid".into(), GridVal::Str(gid.to_string()));
        m.insert("sphere".into(), GridVal::Int(sp as i64));
        m.insert("bytes".into(), GridVal::Int(src.len() as i64));
        Ok(GridVal::Map(m))
    }

    fn verify_all(&mut self) -> VerifyReport {
        let ids: Vec<String> = self.grids.keys().cloned().collect();
        let (mut passed, mut failed, mut raw_total, mut max_bytes) = (0usize, 0usize, 0usize, 0usize);
        let mut failures = Vec::new();
        for id in &ids {
            let Some((bytes, tests)) = self.grids.get(id).map(|g| (g.bytes, g.tests.clone())) else { continue; };
            raw_total += bytes;
            if bytes > max_bytes { max_bytes = bytes; }
            if bytes > GRID_MAX_BYTES { failed += 1; failures.push(format!("{id}::size_12kb")); continue; }
            for (tn, ce) in tests {
                let mut frame = vec![GridVal::Null; ce.frame_size];
                match self.eval_expr(&ce.expr, &mut frame, id, 0) {
                    Ok(v) if v.as_bool() => passed += 1,
                    Ok(_) => { failed += 1; failures.push(format!("{id}::{tn} (false)")); }
                    Err(e) => { failed += 1; failures.push(format!("{id}::{tn} ({e})")); }
                }
            }
        }
        VerifyReport { ok: failed == 0, grids: ids.len(), passed, failed, raw_total_bytes: raw_total, max_capsule_bytes: max_bytes, failures }
    }

    fn pack_fabric(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"K12F");
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&(self.lexicon.words.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.grids.len() as u32).to_le_bytes());
        for w in &self.lexicon.words {
            out.extend_from_slice(&(w.len() as u16).to_le_bytes());
            out.extend_from_slice(w.as_bytes());
        }
        for g in self.grids.values() {
            out.extend_from_slice(&(g.id.len() as u16).to_le_bytes());
            out.extend_from_slice(g.id.as_bytes());
            out.push(g.sphere);
            out.extend_from_slice(&hex_to_32(&g.sha256).unwrap_or([0u8; 32]));
            out.extend_from_slice(&(g.bytes as u32).to_le_bytes());
            out.extend_from_slice(&(g.raw_tokens.len() as u32).to_le_bytes());
            for t in &g.raw_tokens {
                let wid = self.lexicon.index.get(t).copied().unwrap_or(0);
                out.extend_from_slice(&wid.to_le_bytes());
            }
        }
        // K12F v2: word_lexicon binary snapshot
        out.extend_from_slice(&(self.word_lexicon.total_refs as u64).to_le_bytes());
        out.extend_from_slice(&(self.word_lexicon.raw_bytes as u64).to_le_bytes());
        out.extend_from_slice(&(self.word_lexicon.words.len() as u32).to_le_bytes());
        for w in &self.word_lexicon.words {
            out.extend_from_slice(&(w.len() as u16).to_le_bytes());
            out.extend_from_slice(w.as_bytes());
        }
        // K12F v2: live binary state snapshot for every grid
        out.extend_from_slice(&(self.grids.len() as u32).to_le_bytes());
        for g in self.grids.values() {
            out.extend_from_slice(&(g.id.len() as u16).to_le_bytes());
            out.extend_from_slice(g.id.as_bytes());
            out.extend_from_slice(&(g.data.len() as u32).to_le_bytes());
            for (k, v) in &g.data {
                out.extend_from_slice(&(k.len() as u16).to_le_bytes());
                out.extend_from_slice(k.as_bytes());
                encode_val(v, &mut out);
            }
        }
        out
    }

    fn save_cold(&mut self, path: &Path) -> Result<(), String> {
        let bytes = self.pack_fabric();
        let tmp = path.with_extension("k12f.tmp");
        fs::write(&tmp, &bytes).map_err(|e| format!("write tmp: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("rename tmp: {e}"))?;
        if self.cold_path.as_deref() == Some(path) {
            self.last_sig = file_sig(path);
        }
        Ok(())
    }

    fn load_fabric(buf: &[u8]) -> Result<Self, String> {
        let mut off = 0usize;
        let need = |o: usize, n: usize| if o + n > buf.len() { Err("truncated K12F".to_string()) } else { Ok(()) };
        need(off, 14)?;
        if &buf[off..off+4] != b"K12F" { return Err("bad K12F magic".into()); }
        off += 4;
        let ver = u16::from_le_bytes([buf[off], buf[off+1]]); off += 2;
        if ver != 1 && ver != 2 { return Err(format!("bad K12F ver {ver}")); }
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
            for _ in 0..tc {
                need(off, 4)?;
                let wid = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
                if let Some(w) = words.get(wid) { src.push_str(w); }
            }
            if src.len() != rl || sha256_hex(&src) != sh { return Err(format!("integrity mismatch: {id}")); }
            fab.register_source_opts(&src, Some(&id), Some(sp), eval_data)?;
        }
        if ver == 2 {
            need(off, 20)?;
            let total_refs = u64::from_le_bytes(buf[off..off+8].try_into().unwrap()) as usize; off += 8;
            let raw_bytes = u64::from_le_bytes(buf[off..off+8].try_into().unwrap()) as usize; off += 8;
            let wwc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
            let mut wwords = Vec::with_capacity(wwc);
            let mut windex = HashMap::with_capacity(wwc);
            for i in 0..wwc {
                need(off, 2)?;
                let l = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2;
                need(off, l)?;
                let w = String::from_utf8_lossy(&buf[off..off+l]).to_string(); off += l;
                windex.insert(w.clone(), i as u32);
                wwords.push(w);
            }
            fab.word_lexicon = UnifiedLexicon { words: wwords, index: windex, total_refs, raw_bytes };
            need(off, 4)?;
            let sc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
            for _ in 0..sc {
                need(off, 2)?;
                let il = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2;
                need(off, il + 4)?;
                let id = String::from_utf8_lossy(&buf[off..off+il]).to_string(); off += il;
                let dc = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()) as usize; off += 4;
                let mut dmap = BTreeMap::new();
                for _ in 0..dc {
                    need(off, 2)?;
                    let kl = u16::from_le_bytes([buf[off], buf[off+1]]) as usize; off += 2;
                    need(off, kl)?;
                    let k = String::from_utf8_lossy(&buf[off..off+kl]).to_string(); off += kl;
                    let v = decode_val(buf, &mut off, 0)?;
                    dmap.insert(k, v);
                }
                if let Some(g) = fab.grids.get_mut(&id) { g.data = dmap; }
            }
        }
        Ok(fab)
    }

    fn open_cold(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        let mut fab = Self::load_fabric(&bytes)?;
        fab.cold_path = Some(path.to_path_buf());
        fab.last_sig = file_sig(path);
        Ok(fab)
    }

    fn refresh_if_stale(&mut self) -> Result<bool, String> {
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

fn default_cold_path() -> PathBuf {
    if let Ok(p) = std::env::var("K12_COLD_FILE") { return PathBuf::from(p); }
    let exe_rel = std::env::current_exe().ok().and_then(|p| p.parent().and_then(|d| d.parent()).and_then(|d| d.parent()).map(|d| d.join("k12_cold.k12f")));
    if let Some(p) = exe_rel { if p.exists() { return p; } }
    PathBuf::from("k12_cold.k12f")
}

fn handle_http_io_or_detach<R: Read, W: Write>(reader: &mut BufReader<R>, writer: &mut W, fab: &mut GridFabric, transport: &str, detach_media: bool) -> (bool, Option<BTreeMap<String, GridVal>>) {
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).is_err() || req_line.trim().is_empty() { return (false, None); }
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
    let mut headers_map = BTreeMap::new();
    for _ in 0..64 {
        let mut h = String::new();
        if reader.read_line(&mut h).is_err() || h.trim().is_empty() { break; }
        if let Some((k, v)) = h.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim().to_string();
            if kl == "content-length" {
                content_len = vt.parse().unwrap_or(0).min(65_536);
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
    req.insert("params".into(), GridVal::Map(params_map));
    req.insert("body".into(), GridVal::Str(body));
    req.insert("headers".into(), GridVal::Map(headers_map));
    req.insert("transport".into(), GridVal::Str(transport.to_string()));
    let (status, headers, resp_body) = match fab.call_grid("WB12", "handle-http", &[GridVal::Map(req)]) {
        Ok(GridVal::Map(m)) => {
            if let Some(GridVal::Map(sp)) = m.get("stream_proxy") {
                let is_media = !sp.get("check_ct_list").map(|v| v.as_bool()).unwrap_or(false)
                    && !sp.get("check_ads").map(|v| v.as_bool()).unwrap_or(false);
                if detach_media && is_media { return (true, Some(sp.clone())); }
                handle_stream_proxy(sp, writer, Some(fab));
                return (true, None);
            }
            let st = m.get("status").map(|v| v.as_i64()).unwrap_or(200);
            let bd = m.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
            let mut hs = Vec::new();
            if let Some(GridVal::Map(hm)) = m.get("headers") {
                for (k, v) in hm { hs.push(format!("{k}: {}\r\n", v.as_str_owned())); }
            }
            (st, hs.join(""), bd)
        }
        Ok(v) => (200, "Content-Type: application/json\r\n".into(), v.to_json()),
        Err(e) => (500, "Content-Type: text/plain\r\n".into(), e),
    };
    let reason = http_reason(status);
    let head = format!("HTTP/1.1 {status} {reason}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", resp_body.len());
    let _ = writer.write_all(head.as_bytes());
    let _ = writer.write_all(resp_body.as_bytes());
    let _ = writer.flush();
    (true, None)
}

fn handle_http_io<R: Read, W: Write>(reader: &mut BufReader<R>, writer: &mut W, fab: &mut GridFabric, transport: &str) -> bool {
    handle_http_io_or_detach(reader, writer, fab, transport, false).0
}

fn host_http_fetch_err(url: &str, driver: &str, err: &str) -> GridVal {
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(false));
    m.insert("url".into(), GridVal::Str(url.to_string()));
    m.insert("driver".into(), GridVal::Str(driver.to_string()));
    m.insert("error".into(), GridVal::Str(err.to_string()));
    GridVal::Map(m)
}

fn extract_fetch_host(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return None;
    };
    let end = rest.find(|c| matches!(c, '/' | '?' | '#')).unwrap_or(rest.len());
    let auth = &rest[..end];
    let host_port = auth.rsplit('@').next().unwrap_or(auth);
    let host = if host_port.starts_with('[') {
        let br = host_port.find(']')?;
        &host_port[..=br]
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() { None } else { Some(host.to_string()) }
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
        426 => "Upgrade Required",
        502 => "Bad Gateway",
        _ => "OK",
    }
}

fn is_ssrf_ip_host(host: &str, allow_local: bool) -> Option<&'static str> {
    let is_always_ssrf = host == "metadata.google.internal"
        || host == "0.0.0.0"
        || host.starts_with("169.254.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || is_rfc1918_172(host);
    let is_loopback = host == "localhost"
        || host.ends_with(".localhost")
        || host.starts_with("127.")
        || host == "::1"
        || host == "[::1]";
    if is_always_ssrf || (is_loopback && !allow_local) {
        return Some("blocked_ssrf_host");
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

fn parse_curl_http_output(raw: &[u8], orig_url: &str) -> (String, bool, String, Vec<u8>) {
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

fn percent_decode(s: &str) -> String {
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

struct FetchPolicy {
    blocked: bool,
    ipv4: bool,
    #[cfg_attr(not(test), allow(dead_code))]
    skip_range: bool,
    #[cfg_attr(not(test), allow(dead_code))]
    media_cdn: bool,
    ua: String,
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

fn query_grid_fetch_policy(fab: &mut GridFabric, host: &str) -> FetchPolicy {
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
    if check_ct_list || check_ads {
        let Some(f) = fab.as_deref_mut() else {
            write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"no_fabric\"}"); return;
        };
        let mut cmd = std::process::Command::new("curl");
        if ipv4 { cmd.arg("-4"); }
        let out = match cmd.args(["-fsSL", "-i", "-w", "\n__K12_EFF_URL__%{url_effective}", "--max-time", &max_time, "--max-filesize", &max_bytes_s, "--proto", proto, "--proto-redir", proto, "-A", ua, "--", u]).output() {
            Ok(o) if o.status.success() => o,
            _ => { write_simple_json(writer, "502 Bad Gateway", "{\"ok\":false,\"error\":\"asset_fetch_failed\"}"); return; }
        };
        let (eff_url, _emb, content_type, body_bytes) = parse_curl_http_output(&out.stdout, u);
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
    let mut cmd = std::process::Command::new("curl");
    if ipv4 { cmd.arg("-4"); }
    cmd.args(["-fsSL", "-i", "--max-time", &max_time, "--max-filesize", &max_bytes_s, "--proto", proto, "--proto-redir", proto, "-A", ua]);
    if let Some(rg) = clean_range_val(&get_s("range")) { cmd.args(["-H", &format!("Range: {rg}")]); }
    let mut child = match cmd.args(["--", u]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn() {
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

fn host_http_fetch_opts(raw_url: &str, post_body: Option<&str>, allow_local: bool, mut fab: Option<&mut GridFabric>) -> GridVal {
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
    let plugin = std::env::var("K12_FETCH_PLUGIN").ok().filter(|s| !s.trim().is_empty());
    let (driver, out_res) = if let Some(cmd) = plugin {
        let mut c = std::process::Command::new(&cmd);
        let wait_ms = std::env::var("K12_FETCH_WAIT_MS").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "3500".into());
        c.arg(url)
            .env("K12_FETCH_URL", url)
            .env("K12_FETCH_MAX_BYTES", "1200000")
            .env("K12_FETCH_WAIT_MS", wait_ms);
        if let Some(b) = post_body {
            c.env("K12_FETCH_METHOD", "POST").env("K12_FETCH_BODY", b);
        }
        ("plugin", c.output())
    } else {
        let mut c = std::process::Command::new("curl");
        if pol.ipv4 { c.arg("-4"); }
        c.args(["-fsSL", "-i", "-w", "\n__K12_EFF_URL__%{url_effective}", "--max-time", "10", "--max-filesize", "2097152", "--proto", "=http,https", "--proto-redir", "=http,https", "-A", &pol.ua]);
        if let Some(b) = post_body {
            c.args(["-X", "POST", "-H", "Content-Type: application/json", "-d", b]);
        } else {
            c.args(["-H", "Accept: text/html,application/xhtml+xml,application/json,*/*;q=0.8", "-H", "Sec-Fetch-Mode: navigate"]);
        }
        c.args(["--", url]);
        ("curl", c.output())
    };
    match out_res {
        Err(e) => host_http_fetch_err(url, driver, &format!("spawn_err:{e}")),
        Ok(out) if !out.status.success() => {
            let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let snippet = if err_txt.is_empty() {
                format!("exit_{}", out.status.code().unwrap_or(-1))
            } else {
                err_txt.chars().take(180).collect()
            };
            host_http_fetch_err(url, driver, &snippet)
        }
        Ok(out) => {
            let (effective_url, embeddable, content_type, body_bytes) = if driver == "curl"
                || out.stdout.starts_with(b"HTTP/")
                || find_subseq(&out.stdout, b"\n__K12_EFF_URL__").is_some()
            {
                let parsed = parse_curl_http_output(&out.stdout, url);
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
                (url.to_string(), false, "text/html".into(), out.stdout)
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
            GridVal::Map(m)
        }
    }
}

fn host_http_fetch(raw_url: &str, post_body: Option<&str>, fab: Option<&mut GridFabric>) -> GridVal {
    let allow_local = std::env::var("K12_FETCH_ALLOW_LOCAL")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    host_http_fetch_opts(raw_url, post_body, allow_local, fab)
}

fn handle_http_conn(mut stream: TcpStream, fab: &mut GridFabric, transport: &str) {
    let mut reader = BufReader::new(match stream.try_clone() { Ok(c) => c, Err(_) => return });
    let (_, detached) = handle_http_io_or_detach(&mut reader, &mut stream, fab, transport, true);
    drop(reader);
    if let Some(sp) = detached {
        std::thread::spawn(move || { handle_stream_proxy(&sp, &mut stream, None); });
    }
}

fn serve_with_tls_plugin(plugin_cmd: &str, port: u16, cert: &str, key: &str, cold_path: &Path) {
    let mut fab = match GridFabric::open_cold(cold_path) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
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
    for conn in listener.incoming().flatten() {
        if let Err(e) = fab.refresh_if_stale() { eprintln!("RELOAD_ERR: {e}"); }
        handle_http_conn(conn, &mut fab, "tls_plugin");
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn extract_nums(s: &str) -> Vec<GridVal> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let is_neg = b[i] == b'-' && i + 1 < b.len() && b[i + 1].is_ascii_digit()
            && (i == 0 || matches!(b[i - 1], b' ' | b'(' | b'=' | b':' | b',' | b'$'));
        if is_neg || b[i].is_ascii_digit() {
            let st = i;
            if is_neg { i += 1; }
            let mut has_dot = false;
            while i < b.len() && (b[i].is_ascii_digit() || (b[i] == b',' && i + 1 < b.len() && b[i + 1].is_ascii_digit()) || (b[i] == b'.' && !has_dot && i + 1 < b.len() && b[i + 1].is_ascii_digit())) {
                if b[i] == b'.' { has_dot = true; }
                i += 1;
            }
            let clean: String = s[st..i].chars().filter(|&c| c != ',').collect();
            if has_dot {
                if let Ok(f) = clean.parse::<f64>() { out.push(GridVal::Float(f)); }
            } else if let Ok(iv) = clean.parse::<i64>() {
                out.push(GridVal::Int(iv));
            }
        } else {
            i += 1;
        }
    }
    out
}

fn eval_arith(raw: &str) -> Option<f64> {
    let s: String = raw.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    if s.is_empty() || !s.chars().any(|c| c.is_ascii_digit()) { return None; }
    if !s.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '/' | '^' | '(' | ')' | '.')) {
        return None;
    }
    struct Arith<'a> { b: &'a [u8], i: usize }
    impl<'a> Arith<'a> {
        fn expr(&mut self) -> Option<f64> {
            let mut v = self.term()?;
            while self.i < self.b.len() {
                match self.b[self.i] {
                    b'+' => { self.i += 1; v += self.term()?; }
                    b'-' => { self.i += 1; v -= self.term()?; }
                    _ => break,
                }
            }
            Some(v)
        }
        fn term(&mut self) -> Option<f64> {
            let mut v = self.power()?;
            while self.i < self.b.len() {
                match self.b[self.i] {
                    b'*' => { self.i += 1; v *= self.power()?; }
                    b'/' => { self.i += 1; let d = self.power()?; if d.abs() < 1e-18 { return None; } v /= d; }
                    _ => break,
                }
            }
            Some(v)
        }
        fn power(&mut self) -> Option<f64> {
            let base = self.unary()?;
            if self.b.get(self.i) == Some(&b'^') {
                self.i += 1;
                let exp = self.power()?;
                Some(base.powf(exp))
            } else { Some(base) }
        }
        fn unary(&mut self) -> Option<f64> {
            if self.b.get(self.i) == Some(&b'-') { self.i += 1; return Some(-self.unary()?); }
            if self.b.get(self.i) == Some(&b'+') { self.i += 1; return self.unary(); }
            if self.b.get(self.i) == Some(&b'(') {
                self.i += 1;
                let v = self.expr()?;
                if self.b.get(self.i) != Some(&b')') { return None; }
                self.i += 1;
                return Some(v);
            }
            let st = self.i;
            while self.i < self.b.len() && (self.b[self.i].is_ascii_digit() || self.b[self.i] == b'.') { self.i += 1; }
            if self.i == st { return None; }
            std::str::from_utf8(&self.b[st..self.i]).ok()?.parse::<f64>().ok()
        }
    }
    let mut p = Arith { b: s.as_bytes(), i: 0 };
    let val = p.expr()?;
    if p.i == p.b.len() && val.is_finite() { Some(val) } else { None }
}

fn parse_cli_arg(s: &str) -> GridVal {
    let t = s.trim();
    if t.starts_with('{') || t.starts_with('[') || (t.starts_with('"') && t.ends_with('"')) {
        if let Ok(v) = json_parse(t) { return v; }
    }
    if t == "null" { GridVal::Null }
    else if t == "true" { GridVal::Bool(true) }
    else if t == "false" { GridVal::Bool(false) }
    else if let Ok(i) = t.parse::<i64>() { GridVal::Int(i) }
    else if let Ok(f) = t.parse::<f64>() { GridVal::Float(f) }
    else { GridVal::Str(t.to_string()) }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("--verify-all");
    match cmd {
        "--seed" => {
            let (Some(dir), Some(out)) = (args.get(2), args.get(3)) else {
                eprintln!("Usage: k12_pure --seed <blueprints_dir> <out_cold_file>");
                std::process::exit(2);
            };
            let mut fab = GridFabric::default();
            if let Err(e) = fab.load_dir(Path::new(dir)) { eprintln!("SEED_LOAD_ERR: {e}"); std::process::exit(1); }
            let rep = fab.verify_all();
            if !rep.ok { eprintln!("SEED_VERIFY_FAIL: {:?}", rep.failures); std::process::exit(1); }
            if let Err(e) = fab.save_cold(Path::new(out)) { eprintln!("SEED_SAVE_ERR: {e}"); std::process::exit(1); }
            let sz = fs::metadata(out).map(|m| m.len()).unwrap_or(0);
            println!("{{\"ok\":true,\"k12f_ver\":2,\"grids\":{},\"passed\":{},\"failed\":0,\"raw_total_bytes\":{},\"max_capsule_bytes\":{},\"k12f_bytes\":{},\"source_lexicon\":{},\"word_lexicon\":{}}}",
                rep.grids, rep.passed, rep.raw_total_bytes, rep.max_capsule_bytes, sz, fab.lexicon.stats_val().to_json(), fab.word_lexicon.stats_val().to_json());
        }
        "--verify-all" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let rep = fab.verify_all();
            let packed = fab.pack_fabric();
            let mut rel = match GridFabric::load_fabric(&packed) { Ok(r) => r, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let rep2 = rel.verify_all();
            let ok = rep.ok && rep2.ok;
            println!("{{\"ok\":{},\"runtime\":\"k12-pure-v2\",\"k12f_ver\":2,\"grids\":{},\"passed\":{},\"failed\":{},\"reloaded_passed\":{},\"reloaded_failed\":{},\"raw_total_bytes\":{},\"max_capsule_bytes\":{},\"k12f_bytes\":{},\"source_lexicon\":{},\"word_lexicon\":{}}}",
                ok, rep.grids, rep.passed, rep.failed, rep2.passed, rep2.failed, rep.raw_total_bytes, rep.max_capsule_bytes, packed.len(), fab.lexicon.stats_val().to_json(), fab.word_lexicon.stats_val().to_json());
            if !ok { eprintln!("FAILURES: {:?} {:?}", rep.failures, rep2.failures); std::process::exit(1); }
        }
        "--chat" => {
            let mut cold = default_cold_path();
            let mut plain = false;
            let mut parts = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--plain" { plain = true; i += 1; continue; }
                parts.push(args[i].clone()); i += 1;
            }
            if parts.is_empty() { eprintln!("Usage: k12_pure --chat <prompt> [--plain] [--cold <file>]"); std::process::exit(2); }
            let prompt = parts.join(" ");
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            match fab.call_grid("NM12", "chat", &[GridVal::Str(prompt)]) {
                Ok(v) => {
                    if plain {
                        if let GridVal::Map(ref m) = v {
                            println!("{}", m.get("reply").map(|r| r.as_str_owned()).unwrap_or_else(|| v.to_json()));
                        } else { println!("{}", v.as_str_owned()); }
                    } else { println!("{}", v.to_json()); }
                }
                Err(e) => { eprintln!("CHAT_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--call" => {
            let mut cold = default_cold_path();
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            if pos_args.len() < 2 { eprintln!("Usage: k12_pure --call <GRID> <FN> [args...] [--cold <file>]"); std::process::exit(2); }
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let call_args: Vec<GridVal> = pos_args[2..].iter().map(|s| parse_cli_arg(s)).collect();
            match fab.call_grid(&pos_args[0], &pos_args[1], &call_args) {
                Ok(v) => println!("{}", v.to_json()),
                Err(e) => { eprintln!("CALL_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--define" => {
            let mut cold = default_cold_path();
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            if pos_args.len() < 3 { eprintln!("Usage: k12_pure --define <GRID> <SPHERE> <SRC> [--cold <file>]"); std::process::exit(2); }
            let sp: u8 = pos_args[1].parse().unwrap_or(1);
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            match fab.define_grid_atomic(&pos_args[0], sp, &pos_args[2]) {
                Ok(v) => println!("{}", v.to_json()),
                Err(e) => { eprintln!("DEFINE_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--mcp" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let stdin = std::io::stdin();
            let mut stdout = std::io::stdout();
            for line_res in stdin.lock().lines() {
                let Ok(line) = line_res else { break };
                if line.trim().is_empty() { continue; }
                if let Err(e) = fab.refresh_if_stale() { eprintln!("RELOAD_ERR: {e}"); }
                if let Ok(v) = fab.call_grid("MC12", "handle-rpc", &[GridVal::Str(line)]) {
                    let s = v.as_str_owned();
                    if !s.is_empty() && s != "null" {
                        let _ = stdout.write_all(s.as_bytes());
                        let _ = stdout.write_all(b"\n");
                        let _ = stdout.flush();
                    }
                }
            }
        }
        "--serve" => {
            let port: u16 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(8092);
            let p = args.get(3).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let listener = match TcpListener::bind(("127.0.0.1", port)) { Ok(l) => l, Err(e) => { eprintln!("BIND_ERR: {e}"); std::process::exit(1); } };
            for conn in listener.incoming().flatten() {
                if let Err(e) = fab.refresh_if_stale() { eprintln!("RELOAD_ERR: {e}"); }
                handle_http_conn(conn, &mut fab, "plain_local");
            }
        }
        "--serve-http-stdio" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            if let Err(e) = fab.refresh_if_stale() { eprintln!("RELOAD_ERR: {e}"); }
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            let mut reader = BufReader::new(stdin.lock());
            let mut writer = stdout.lock();
            while handle_http_io(&mut reader, &mut writer, &mut fab, "tls_plugin") {}
        }
        "--serve-tls-plugin" => {
            let (Some(plugin), Some(port_s), Some(cert), Some(key)) = (args.get(2), args.get(3), args.get(4), args.get(5)) else {
                eprintln!("Usage: k12_pure --serve-tls-plugin <plugin_cmd> <port> <cert.pem> <key.pem> [cold]");
                std::process::exit(2);
            };
            let port: u16 = port_s.parse().unwrap_or(8443);
            let p = args.get(6).map(PathBuf::from).unwrap_or_else(default_cold_path);
            serve_with_tls_plugin(plugin, port, cert, key, &p);
        }
        "--serve-tls" => {
            let (Some(port_s), Some(cert), Some(key)) = (args.get(2), args.get(3), args.get(4)) else {
                eprintln!("Usage: k12_pure --serve-tls <port> <cert.pem> <key.pem> [cold] (set K12_TLS_PLUGIN)");
                std::process::exit(2);
            };
            let port: u16 = port_s.parse().unwrap_or(8443);
            let p = args.get(5).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let plugin = std::env::var("K12_TLS_PLUGIN").ok().or_else(|| {
                std::env::var_os("PATH").and_then(|paths| {
                    std::env::split_paths(&paths).map(|d| d.join("caddy")).find(|c| c.is_file()).map(|c| c.to_string_lossy().to_string())
                })
            });
            match plugin {
                Some(cmd) => serve_with_tls_plugin(&cmd, port, cert, key, &p),
                None => {
                    eprintln!("TLS_PLUGIN_MISSING: set K12_TLS_PLUGIN to a plugin executable accepting K12_TLS_LISTEN, K12_TLS_UPSTREAM, K12_TLS_CERT, K12_TLS_KEY, K12_TLS_ALPN");
                    std::process::exit(2);
                }
            }
        }
        _ => {
            eprintln!("Usage: k12_pure [--seed <dir> <cold> | --verify-all [cold] | --chat <p> | --call <G> <F> [args...] | --define <G> <SP> <SRC> | --mcp [cold] | --serve <port> [cold] | --serve-http-stdio [cold] | --serve-tls-plugin <cmd> <port> <cert> <key> [cold] | --serve-tls <port> <cert> <key> [cold]]");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_and_grid_define_rollback_work() {
        let parsed = json_parse("{\"a\":1,\"b\":[true,null,\"hi\\n\"]}").expect("json_parse");
        assert_eq!(parsed.to_json(), "{\"a\":1,\"b\":[true,null,\"hi\\n\"]}");

        let mut fab = GridFabric::default();
        fab.define_grid_atomic("T1", 1, "(grid \"T1\" (sphere 1) (fn f () 42) (test \"ok\" (== (f) 42)))").expect("define ok");
        assert_eq!(fab.call_grid("T1", "f", &[]).unwrap().as_i64(), 42);

        let err = fab.define_grid_atomic("T1", 1, "(grid \"T1\" (sphere 1) (fn f () 99) (test \"bad\" (== (f) 42)))");
        assert!(err.is_err());
        assert_eq!(fab.call_grid("T1", "f", &[]).unwrap().as_i64(), 42, "rollback failed");

        let packed = fab.pack_fabric();
        let mut reloaded = GridFabric::load_fabric(&packed).expect("k12f reload");
        assert!(reloaded.verify_all().ok);
    }

    #[test]
    fn math_and_linalg_ops_work() {
        let mut fab = GridFabric::default();
        let src = r#"(grid "LA1" (sphere 9)
          (test "exp_ok" (< (abs (- (exp 0) 1.0)) 0.000001))
          (test "log_ok" (< (abs (- (log (exp 2.5)) 2.5)) 0.000001))
          (test "tanh_ok" (and (< (abs (tanh 0)) 0.000001) (> (tanh 3.0) 0.99)))
          (test "dot_ok" (< (abs (- (dot (list 1 2 3) (list 4 5 6)) 32.0)) 0.000001))
          (test "matvec_ok" (== (matvec (list (list 1 2) (list 3 4)) (list 5 6)) (list 17.0 39.0)))
          (test "axpy_ok" (== (vec-axpy 2.0 (list 1 3) -1.0 (list 4 1)) (list -2.0 5.0)))
          (test "outer_add_ok" (== (outer-add (list (list 1 0) (list 0 1)) 0.5 2.0 (list 1 3) (list 2 1)) (list (list 4.5 2.0) (list 12.0 6.5)))))"#;
        fab.define_grid_atomic("LA1", 9, src).expect("la1 define");
        assert!(fab.verify_all().ok);
    }

    #[test]
    fn nested_closures_and_let_shadowing_work() {
        let mut fab = GridFabric::default();
        let src = r#"(grid "CLX" (sphere 9)
          (fn deep (a)
            (let ((b (+ a 1)))
              (map (list 10) (lam (x)
                (let ((c (+ x b)))
                  (map (list 100) (lam (y) (+ a (+ b (+ c y))))))))))
          (fn shadow (x)
            (let ((v (let ((x (+ x 10))) (* x 2))))
              (+ v x)))
          (test "deep_cap" (== (get (get (deep 5) 0) 0) 127))
          (test "shadow_ok" (== (shadow 3) 29))
          (test "vec_mul_ok" (== (vec-mul (list 2 3 4) (list 5 -2 0.5)) (list 10.0 -6.0 2.0)))
          (test "matvec_t_ok" (== (matvec-t (list (list 1 2 3) (list 4 5 6)) (list 10 2)) (list 18.0 30.0 42.0))))"#;
        fab.define_grid_atomic("CLX", 9, src).expect("clx define");
        assert!(fab.verify_all().ok);
    }

    #[test]
    fn k12f_v2_persists_binary_state_without_retrain() {
        let mut fab = GridFabric::default();
        let src = r#"(grid "ST1" (sphere 1)
          (data "count" 1)
          (data "wid" (intern "quantum_grid"))
          (fn bump () (grid-set-data "ST1" "count" (+ (grid-data "ST1" "count") 99)))
          (fn val () (grid-data "ST1" "count"))
          (fn wid_str () (word (grid-data "ST1" "wid"))))"#;
        fab.define_grid_atomic("ST1", 1, src).expect("st1 define");
        fab.call_grid("ST1", "bump", &[]).expect("bump");
        assert_eq!(fab.call_grid("ST1", "val", &[]).unwrap().as_i64(), 100);
        let packed = fab.pack_fabric();
        assert_eq!(u16::from_le_bytes([packed[4], packed[5]]), 2);
        let mut rel = GridFabric::load_fabric(&packed).expect("v2 reload");
        assert_eq!(rel.call_grid("ST1", "val", &[]).unwrap().as_i64(), 100, "binary state lost");
        assert_eq!(rel.call_grid("ST1", "wid_str", &[]).unwrap().as_str_owned(), "quantum_grid", "word lexicon lost");
    }

    #[test]
    fn word_id_is_readonly_and_exact() {
        let mut fab = GridFabric::default();
        let src = r#"(grid "WI1" (sphere 1)
          (fn probe (w) (word-id w))
          (fn add (w) (intern w))
          (fn getw (id) (word id))
          (fn refs () (get (lexicon-stats) "total_refs")))"#;
        fab.define_grid_atomic("WI1", 1, src).expect("wi1 define");
        let before = fab.call_grid("WI1", "refs", &[]).unwrap().as_i64();
        assert_eq!(fab.call_grid("WI1", "probe", &[GridVal::Str("never_seen".into())]).unwrap().as_i64(), -1);
        assert_eq!(fab.call_grid("WI1", "refs", &[]).unwrap().as_i64(), before, "word-id must not mutate lexicon");
        let wid = fab.call_grid("WI1", "add", &[GridVal::Str("bm25_tok".into())]).unwrap().as_i64();
        assert!(wid >= 0);
        assert_eq!(fab.call_grid("WI1", "probe", &[GridVal::Str("bm25_tok".into())]).unwrap().as_i64(), wid);
        assert_eq!(fab.call_grid("WI1", "getw", &[GridVal::Int(wid)]).unwrap().as_str_owned(), "bm25_tok");

        fab.apply_op(OpId::GridMapPut, &[GridVal::Str("WI1".into()), GridVal::Str("m".into()), GridVal::Str("a".into()), GridVal::Int(7)], 0).unwrap();
        assert_eq!(fab.apply_op(OpId::GridMapGet, &[GridVal::Str("WI1".into()), GridVal::Str("m".into()), GridVal::Str("a".into())], 0).unwrap().as_i64(), 7);
        assert!(matches!(fab.apply_op(OpId::GridMapGet, &[GridVal::Str("WI1".into()), GridVal::Str("m".into()), GridVal::Str("miss".into())], 0).unwrap(), GridVal::Null));
        fab.apply_op(OpId::GridMapPut2, &[GridVal::Str("WI1".into()), GridVal::Str("p".into()), GridVal::Str("w1".into()), GridVal::Str("d1".into()), GridVal::Int(3)], 0).unwrap();
        let inner = fab.apply_op(OpId::GridMapGet, &[GridVal::Str("WI1".into()), GridVal::Str("p".into()), GridVal::Str("w1".into())], 0).unwrap();
        assert_eq!(inner.to_json(), "{\"d1\":3}");
    }

    #[test]
    fn refresh_if_stale_reloads_external_disk_updates() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("k12_pure_reload_{}_{}.k12f", std::process::id(), stamp));
        let mut writer = GridFabric::default();
        writer.define_grid_atomic("BASE1", 1, "(grid \"BASE1\" (sphere 1) (fn v () 1) (test \"ok\" (== (v) 1)))").unwrap();
        writer.save_cold(&path).unwrap();

        let mut reader = GridFabric::open_cold(&path).unwrap();
        assert!(!reader.refresh_if_stale().unwrap(), "freshly opened store should not reload");

        // Self-save updates last_sig so reader does not redundantly reload its own write.
        reader.define_grid_atomic("SELF1", 1, "(grid \"SELF1\" (sphere 1) (fn v () 2) (test \"ok\" (== (v) 2)))").unwrap();
        assert!(!reader.refresh_if_stale().unwrap(), "self-save should not trigger reload");

        // External process mutates disk with a new grid.
        let mut external = GridFabric::open_cold(&path).unwrap();
        external.define_grid_atomic("EXT12", 12, "(grid \"EXT12\" (sphere 12) (fn ping () 42) (test \"ok\" (== (ping) 42)))").unwrap();
        assert!(reader.grids.get("EXT12").is_none());

        assert!(reader.refresh_if_stale().unwrap(), "external update must trigger reload");
        assert_eq!(reader.call_grid("EXT12", "ping", &[]).unwrap().as_i64(), 42);
        assert!(!reader.refresh_if_stale().unwrap(), "second check with unchanged disk must not reload");

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn grid_delete_removes_and_persists() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("k12_pure_del_{}_{}.k12f", std::process::id(), stamp));
        let mut fab = GridFabric::default();
        fab.cold_path = Some(path.clone());
        fab.define_grid_atomic("DEL1", 1, "(grid \"DEL1\" (sphere 1) (fn v () 9) (test \"ok\" (== (v) 9)))").unwrap();
        let miss = fab.apply_op(OpId::GridDelete, &[GridVal::Str("NOPE".into())], 0).unwrap();
        assert_eq!(miss.to_json(), "{\"error\":\"grid not found: NOPE\",\"ok\":false}");
        let ok = fab.apply_op(OpId::GridDelete, &[GridVal::Str("DEL1".into())], 0).unwrap();
        assert_eq!(ok.to_json(), "{\"deleted\":\"DEL1\",\"ok\":true}");
        assert!(fab.grids.get("DEL1").is_none());
        let rel = GridFabric::open_cold(&path).unwrap();
        assert!(rel.grids.get("DEL1").is_none(), "deleted grid must not persist in K12F v2");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn http_io_forwards_headers_and_transport_to_wb12() {
        let mut fab = GridFabric::default();
        let src = r#"(grid "WB12" (sphere 11)
          (fn handle-http (req)
            (let ((hs (get req "headers")))
              (map-of "status" 200
                "headers" (map-of "Content-Type" "application/json")
                "body" (json-str (map-of
                  "transport" (get req "transport")
                  "proto" (get hs "x-forwarded-proto")
                  "alpn" (get hs "x-tls-alpn")))))))"#;
        fab.define_grid_atomic("WB12", 11, src).unwrap();
        let raw = b"GET /probe HTTP/1.1\r\nHost: k12.beto.group\r\nX-Forwarded-Proto: https\r\nX-Tls-Alpn: khttp/12\r\n\r\n";
        let mut reader = BufReader::new(&raw[..]);
        let mut out = Vec::new();
        assert!(handle_http_io(&mut reader, &mut out, &mut fab, "tls_plugin"));
        let resp = String::from_utf8(out).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(resp.contains("\"transport\":\"tls_plugin\""));
        assert!(resp.contains("\"proto\":\"https\""));
        assert!(resp.contains("\"alpn\":\"khttp/12\""));
    }

    #[test]
    fn http_fetch_guards_and_fetches_local() {
        let mut fab = GridFabric::open_cold(&PathBuf::from("k12_cold.k12f")).expect("open cold");
        let priv_res = host_http_fetch_opts("https://dev.beto.group/secret", None, false, Some(&mut fab)).to_json();
        assert!(priv_res.contains("\"blocked_private_domain\""), "{priv_res}");
        let sch_res = host_http_fetch_opts("file:///etc/passwd", None, false, None).to_json();
        assert!(sch_res.contains("\"invalid_scheme\""), "{sch_res}");
        let meta_res = host_http_fetch_opts("http://169.254.169.254/latest", None, false, None).to_json();
        assert!(meta_res.contains("\"blocked_ssrf_host\""), "{meta_res}");
        let loop_res = host_http_fetch_opts("http://127.0.0.1:9/", None, false, None).to_json();
        assert!(loop_res.contains("\"blocked_ssrf_host\""), "{loop_res}");
        let rfc_res = host_http_fetch_opts("http://172.16.0.1/", None, false, None).to_json();
        assert!(rfc_res.contains("\"blocked_ssrf_host\""), "{rfc_res}");

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local test server");
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let body = "<h1>Local Fetch OK</h1>";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        let fetched = host_http_fetch_opts(&format!("http://127.0.0.1:{port}/"), None, true, None);
        server.join().unwrap();
        let j = fetched.to_json();
        assert!(j.contains("\"ok\":true"), "{j}");
        assert!(j.contains("Local Fetch OK"), "{j}");
        assert!(!j.contains("HTTP/1.1"), "headers must be stripped: {j}");
    }

    #[test]
    fn http_fetch_parses_effective_url_and_frame_headers() {
        let redir = b"HTTP/2 301 \r\nlocation: https://www.beto.group/\r\n\r\nHTTP/2 200 \r\ncontent-type: text/html; charset=utf-8\r\n\r\n<!doctype html><h1>OK</h1>\n__K12_EFF_URL__https://www.beto.group/";
        let (eff, emb, ct, body) = parse_curl_http_output(redir, "https://beto.group");
        assert_eq!(eff, "https://www.beto.group/");
        assert!(emb);
        assert_eq!(ct, "text/html; charset=utf-8");
        assert_eq!(String::from_utf8(body).unwrap(), "<!doctype html><h1>OK</h1>");

        let xfo = b"HTTP/2 200\r\nContent-Type: text/html\r\nX-Frame-Options: DENY\r\n\r\n<p>hn</p>\n__K12_EFF_URL__https://news.ycombinator.com/";
        let (_, emb_xfo, _, _) = parse_curl_http_output(xfo, "https://news.ycombinator.com");
        assert!(!emb_xfo);

        let csp = b"HTTP/2 200\r\nContent-Type: text/html\r\nContent-Security-Policy: default-src 'self'; frame-ancestors 'self'\r\n\r\n<p>x</p>\n__K12_EFF_URL__https://a.example/";
        let (_, emb_csp, _, _) = parse_curl_http_output(csp, "https://a.example");
        assert!(!emb_csp);

        let ro = b"HTTP/2 200\r\nContent-Type: text/html\r\nContent-Security-Policy-Report-Only: frame-ancestors 'none'\r\n\r\n<p>ok</p>\n__K12_EFF_URL__https://b.example/";
        let (_, emb_ro, _, _) = parse_curl_http_output(ro, "https://b.example");
        assert!(emb_ro);
    }

    #[test]
    fn media_download_allowlist_and_percent_decode() {
        let mut fab = GridFabric::open_cold(&PathBuf::from("k12_cold.k12f")).expect("open cold");
        for ok_h in [
            "rr3---sn-4g5e.googlevideo.com",
            "scontent-fra3-2.cdninstagram.com",
            "video-fra9-1.xx.fbcdn.net",
            "video.twimg.com",
            "v19.tiktokcdn-us.com",
            "v16.tiktokcdn.com",
            "p16.tiktokcdn-eu.com",
            "www.tikwm.com",
            "tikwm.com",
            "vod-progressive.akamaized.vimeocdn.com",
            "v.redd.it",
            "video.bsky.app",
            "cdn.bsky.app",
            "proxy.piped.private.coffee",
        ] {
            assert!(query_grid_fetch_policy(&mut fab, ok_h).media_cdn, "should allow {ok_h}");
        }
        for bad_h in [
            "dev.beto.group",
            "127.0.0.1",
            "169.254.169.254",
            "evil.com",
            "googlevideo.com.evil.com",
            "piped.private.coffee.evil.com",
        ] {
            assert!(!query_grid_fetch_policy(&mut fab, bad_h).media_cdn, "should block {bad_h}");
        }
        assert!(query_grid_fetch_policy(&mut fab, "www.youtube.com").ipv4);
        assert!(query_grid_fetch_policy(&mut fab, "rr3---sn-4g5e.googlevideo.com").ipv4);
        assert!(query_grid_fetch_policy(&mut fab, "proxy.piped.private.coffee").skip_range);
        assert!(fab.call_grid("TL12", "valid-range", &[GridVal::Str("bytes=0-65535".into())]).unwrap().as_bool());
        assert!(fab.call_grid("TL12", "valid-range", &[GridVal::Str("bytes=1024-".into())]).unwrap().as_bool());
        assert!(!fab.call_grid("TL12", "valid-range", &[GridVal::Str("bytes=0-1\r\nX-Evil: 1".into())]).unwrap().as_bool());
        assert!(!fab.call_grid("TL12", "valid-range", &[GridVal::Str("items=0-1".into())]).unwrap().as_bool());
        assert_eq!(percent_decode("https%3A%2F%2Fvideo.twimg.com%2Fa+b%26c%3D1"), "https://video.twimg.com/a b&c=1");
        assert_eq!(fab.call_grid("TL12", "san-name", &[GridVal::Str("../../my_reel-1!@#".into())]).unwrap().as_str_owned(), "my_reel-1");
        assert_eq!(fab.call_grid("TL12", "san-name", &[GridVal::Str("!!!".into())]).unwrap().as_str_owned(), "k12_video");
    }

    #[test]
    fn http_fetch_supports_post_json_local() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind post test server");
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut got = String::new();
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                got = String::from_utf8_lossy(&buf[..n]).to_string();
                let body = "{\"ok\":true,\"echo\":\"POST_OK\"}";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
            got
        });
        let payload = "{\"grid\":\"RK12\"}";
        let fetched = host_http_fetch_opts(&format!("http://127.0.0.1:{port}/api/mesh/export"), Some(payload), true, None);
        let req = server.join().unwrap();
        assert!(req.starts_with("POST /api/mesh/export"), "{req}");
        assert!(req.contains(payload), "{req}");
        let j = fetched.to_json();
        assert!(j.contains("\"ok\":true"), "{j}");
        assert!(j.contains("POST_OK"), "{j}");
    }

    #[test]
    fn asset_proxy_guards_ssrf_ads_and_mime_types() {
        let cold = std::path::PathBuf::from("k12_cold.k12f");
        let mut fab = GridFabric::open_cold(&cold).expect("open cold");
        for ok_ct in ["text/css", "text/css; charset=utf-8", "image/png", "image/webp", "font/woff2", "application/font-woff2"] {
            assert!(fab.call_grid("TL12", "is-allowed-asset-ct", &[GridVal::Str(ok_ct.into())]).unwrap().as_bool(), "should allow {ok_ct}");
        }
        for bad_ct in ["text/html", "text/html; charset=utf-8", "application/javascript", "text/javascript", "image/svg+xml", "application/json", "text/plain"] {
            assert!(!fab.call_grid("TL12", "is-allowed-asset-ct", &[GridVal::Str(bad_ct.into())]).unwrap().as_bool(), "should block {bad_ct}");
        }
        for (req_path, want_status, want_err) in [
            ("/api/proxy/asset?u=https%3A%2F%2Fdev.beto.group%2Fx.css", "403 Forbidden", "blocked_asset_host"),
            ("/api/proxy/asset?u=http%3A%2F%2F169.254.169.254%2Fa.css", "403 Forbidden", "blocked_asset_host"),
            ("/api/proxy/asset?u=https%3A%2F%2Fgoogleads.g.doubleclick.net%2Fa.png", "403 Forbidden", "blocked_ad_asset"),
        ] {
            let req = format!("GET {req_path} HTTP/1.1\r\nHost: localhost\r\n\r\n");
            let mut reader = BufReader::new(req.as_bytes());
            let mut out = Vec::new();
            assert!(handle_http_io(&mut reader, &mut out, &mut fab, "tls_plugin"));
            let resp = String::from_utf8_lossy(&out);
            assert!(resp.contains(want_status) && resp.contains(want_err), "path={req_path} resp={resp}");
        }
    }
}
