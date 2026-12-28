//! K12 Pure-Grid OS Host I/O (HTTP server, stream proxy, static/public serving, native fetch hooks).
//! Compiled on non-`wasm32` targets only.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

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

pub fn handle_http_io_or_detach<R: Read, W: Write>(reader: &mut BufReader<R>, writer: &mut W, fab: &mut GridFabric, transport: &str, detach_media: bool) -> (bool, Option<BTreeMap<String, GridVal>>) {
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
    req.insert("params".into(), GridVal::map(params_map));
    req.insert("body".into(), GridVal::Str(body));
    req.insert("headers".into(), GridVal::map(headers_map));
    req.insert("transport".into(), GridVal::Str(transport.to_string()));
    let (status, headers, resp_body) = match fab.call_grid("WB12", "handle-http", &[GridVal::map(req)]) {
        Ok(GridVal::Map(m)) => {
            if let Some(GridVal::Map(pp)) = m.get("pack_public") {
                let bytes = fab.pack_fabric_public();
                let ct_c = clean_hdr_val(&pp.get("content_type").map(|v| v.as_str_owned()).unwrap_or_default(), 80);
                let ct = if ct_c.is_empty() { "application/octet-stream" } else { ct_c.as_str() };
                let cc_c = clean_hdr_val(&pp.get("cache_control").map(|v| v.as_str_owned()).unwrap_or_default(), 64);
                let cc = if cc_c.is_empty() { "no-cache" } else { cc_c.as_str() };
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nCache-Control: {cc}\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", bytes.len());
                let _ = writer.write_all(head.as_bytes());
                let _ = writer.write_all(&bytes);
                let _ = writer.flush();
                return (true, None);
            }
            if let Some(GridVal::Map(lf)) = m.get("local_file") {
                let fname = lf.get("file").map(|v| v.as_str_owned()).unwrap_or_default();
                let ok_name = !fname.is_empty()
                    && fname.len() <= 64
                    && !fname.starts_with('.')
                    && !fname.contains("..")
                    && !fname.to_ascii_lowercase().contains("secret")
                    && fname.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
                if !ok_name {
                    write_simple_json(writer, "403 Forbidden", "{\"ok\":false,\"error\":\"invalid_local_file\"}");
                    return (true, None);
                }
                let base_dir = fab.cold_path.as_deref().and_then(|p| p.parent()).unwrap_or_else(|| Path::new("."));
                let full_path = if base_dir.as_os_str().is_empty() { PathBuf::from(&fname) } else { base_dir.join(&fname) };
                match fs::read(&full_path) {
                    Ok(bytes) => {
                        let ct_c = clean_hdr_val(&lf.get("content_type").map(|v| v.as_str_owned()).unwrap_or_default(), 80);
                        let ct = if ct_c.is_empty() { "application/octet-stream" } else { ct_c.as_str() };
                        let cc_c = clean_hdr_val(&lf.get("cache_control").map(|v| v.as_str_owned()).unwrap_or_default(), 64);
                        let cc = if cc_c.is_empty() { "no-cache" } else { cc_c.as_str() };
                        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nCache-Control: {cc}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", bytes.len());
                        let _ = writer.write_all(head.as_bytes());
                        let _ = writer.write_all(&bytes);
                        let _ = writer.flush();
                    }
                    Err(_) => {
                        write_simple_json(writer, "404 Not Found", "{\"ok\":false,\"error\":\"file_not_found\"}");
                    }
                }
                return (true, None);
            }
            if let Some(GridVal::Map(lm)) = m.get("k12_llm") {
                handle_llm_gen(lm, writer, Some(fab));
                return (true, None);
            }
            if let Some(GridVal::Map(sp)) = m.get("stream_proxy") {
                let is_media = !sp.get("check_ct_list").map(|v| v.as_bool()).unwrap_or(false)
                    && !sp.get("check_ads").map(|v| v.as_bool()).unwrap_or(false);
                if detach_media && is_media { return (true, Some((**sp).clone())); }
                handle_stream_proxy(sp, writer, Some(fab));
                return (true, None);
            }
            let st = m.get("status").map(|v| v.as_i64()).unwrap_or(200);
            let bd = m.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
            let mut hs = Vec::new();
            if let Some(GridVal::Map(hm)) = m.get("headers") {
                for (k, v) in hm.iter() { hs.push(format!("{k}: {}\r\n", v.as_str_owned())); }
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

pub fn handle_http_io<R: Read, W: Write>(reader: &mut BufReader<R>, writer: &mut W, fab: &mut GridFabric, transport: &str) -> bool {
    handle_http_io_or_detach(reader, writer, fab, transport, false).0
}

fn host_http_fetch_err(url: &str, driver: &str, err: &str) -> GridVal {
    let mut m = BTreeMap::new();
    m.insert("ok".into(), GridVal::Bool(false));
    m.insert("url".into(), GridVal::Str(url.to_string()));
    m.insert("driver".into(), GridVal::Str(driver.to_string()));
    m.insert("error".into(), GridVal::Str(err.to_string()));
    GridVal::map(m)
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

pub fn host_http_fetch_opts(raw_url: &str, post_body: Option<&str>, allow_local: bool, mut fab: Option<&mut GridFabric>) -> GridVal {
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

fn handle_llm_gen<W: Write>(lm: &BTreeMap<String, GridVal>, writer: &mut W, fab_opt: Option<&mut GridFabric>) {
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
        if let Some(f) = fab_opt {
            if !prompt.trim().is_empty() {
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
            if rag_on && !prompt.trim().is_empty() {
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

pub fn handle_http_conn(mut stream: TcpStream, fab: &mut GridFabric, transport: &str) {
    let mut reader = BufReader::new(match stream.try_clone() { Ok(c) => c, Err(_) => return });
    let (_, detached) = handle_http_io_or_detach(&mut reader, &mut stream, fab, transport, true);
    drop(reader);
    if let Some(sp) = detached {
        std::thread::spawn(move || { handle_stream_proxy(&sp, &mut stream, None); });
    }
}

pub fn serve_loop(listener: TcpListener, mut fab: GridFabric, transport: &str) {
    for conn in listener.incoming().flatten() {
        if let Err(e) = fab.refresh_if_stale() {
            eprintln!("RELOAD_ERR: {e}");
        }
        handle_http_conn(conn, &mut fab, transport);
    }
}

pub fn serve_with_tls_plugin(plugin_cmd: &str, port: u16, cert: &str, key: &str, cold_path: &Path) {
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
