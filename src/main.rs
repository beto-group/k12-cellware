//! K12 Pure-Grid Microkernel (`k12_pure` v2) — ZERO domain logic, ZERO external crates, ZERO Cargo.
//! Stage-0 bootstrap compiled directly via `rustc` (binary default, library with `--cfg k12_lib`).
//! Delegates portable VM execution to `vm.rs` and OS I/O to `host.rs`.
#[cfg_attr(k12_lib, allow(dead_code))]
mod vm;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(k12_lib, allow(dead_code))]
mod host;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(k12_lib, allow(dead_code))]
mod voice;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(k12_lib, allow(dead_code))]
mod llm;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(k12_lib, allow(dead_code))]
mod raster;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(k12_lib, allow(dead_code))]
mod vt_abi;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(k12_lib, allow(dead_code))]
mod sandbox;
#[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
#[cfg_attr(k12_lib, allow(dead_code))]
mod metal;
#[cfg(all(k12_lib, target_arch = "wasm32"))]
mod wasm_abi {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use crate::vm::{json_parse, GridFabric, GridVal};
    struct WasmState {
        fab: Option<GridFabric>,
        last_out: Vec<u8>,
    }
    thread_local! {
        static STATE: RefCell<WasmState> = const {
            RefCell::new(WasmState { fab: None, last_out: Vec::new() })
        };
    }
    fn set_out(bytes: Vec<u8>) -> *const u8 {
        STATE.with(|cell| {
            let mut st = cell.borrow_mut();
            st.last_out = bytes;
            st.last_out.as_ptr()
        })
    }
    fn set_err(msg: &str) -> *const u8 {
        let mut m = BTreeMap::new();
        m.insert("status".into(), GridVal::Int(500));
        m.insert("headers".into(), GridVal::map(BTreeMap::new()));
        let mut body = BTreeMap::new();
        body.insert("ok".into(), GridVal::Bool(false));
        body.insert("error".into(), GridVal::Str(msg.to_string()));
        m.insert("body".into(), GridVal::Str(GridVal::map(body).to_json()));
        set_out(GridVal::map(m).to_json().into_bytes())
    }
    #[no_mangle]
    pub extern "C" fn k12_alloc(len: usize) -> *mut u8 {
        let mut v = Vec::<u8>::with_capacity(len);
        let p = v.as_mut_ptr();
        std::mem::forget(v);
        p
    }
    #[no_mangle]
    pub extern "C" fn k12_free(ptr: *mut u8, len: usize) {
        if !ptr.is_null() && len > 0 {
            unsafe {
                drop(Vec::from_raw_parts(ptr, 0, len));
            }
        }
    }
    #[no_mangle]
    pub extern "C" fn k12_last_len() -> usize {
        STATE.with(|cell| cell.borrow().last_out.len())
    }
    #[no_mangle]
    pub extern "C" fn k12_load_fabric(ptr: *const u8, len: usize) -> i32 {
        if ptr.is_null() || len == 0 {
            set_out(b"empty_fabric".to_vec());
            return -1;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        match GridFabric::load_fabric(slice) {
            Ok(fab) => {
                let count = fab.grids.len() as i32;
                STATE.with(|cell| {
                    let mut st = cell.borrow_mut();
                    st.fab = Some(fab);
                    st.last_out.clear();
                });
                count
            }
            Err(e) => {
                set_out(e.into_bytes());
                -1
            }
        }
    }
    #[no_mangle]
    pub extern "C" fn k12_handle_http(ptr: *const u8, len: usize) -> *const u8 {
        if ptr.is_null() || len == 0 {
            return set_err("empty_request");
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        let Ok(raw) = std::str::from_utf8(slice) else {
            return set_err("bad_utf8");
        };
        let mut req_map = match json_parse(raw) {
            Ok(GridVal::Map(m)) => (*m).clone(),
            Ok(_) => return set_err("request_must_be_object"),
            Err(e) => return set_err(&e),
        };
        req_map.entry("method".into()).or_insert_with(|| GridVal::Str("GET".into()));
        req_map.entry("path".into()).or_insert_with(|| GridVal::Str("/".into()));
        req_map.entry("query".into()).or_insert_with(|| GridVal::Str(String::new()));
        req_map.entry("params".into()).or_insert_with(|| GridVal::map(BTreeMap::new()));
        req_map.entry("headers".into()).or_insert_with(|| GridVal::map(BTreeMap::new()));
        req_map.entry("body".into()).or_insert_with(|| GridVal::Str(String::new()));
        req_map.entry("transport".into()).or_insert_with(|| GridVal::Str("wasm_local".into()));
        STATE.with(|cell| {
            let mut st = cell.borrow_mut();
            let Some(fab) = st.fab.as_mut() else {
                let msg = "{\"status\":503,\"headers\":{\"Content-Type\":\"application/json\"},\"body\":\"{\\\"ok\\\":false,\\\"error\\\":\\\"fabric_not_loaded\\\"}\"}";
                st.last_out = msg.as_bytes().to_vec();
                return st.last_out.as_ptr();
            };
            let out = match fab.call_grid("WB12", "handle-http", &[GridVal::map(req_map)]) {
                Ok(GridVal::Map(m)) => {
                    let status = m.get("status").map(|v| v.as_i64()).unwrap_or(200);
                    let headers = match m.get("headers") {
                        Some(GridVal::Map(hm)) => GridVal::Map(hm.clone()),
                        _ => GridVal::map(BTreeMap::new()),
                    };
                    let body = m.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
                    let mut resp = BTreeMap::new();
                    resp.insert("status".into(), GridVal::Int(status));
                    resp.insert("headers".into(), headers);
                    resp.insert("body".into(), GridVal::Str(body));
                    GridVal::map(resp).to_json()
                }
                Ok(v) => {
                    let mut hm = BTreeMap::new();
                    hm.insert("Content-Type".into(), GridVal::Str("application/json".into()));
                    let mut resp = BTreeMap::new();
                    resp.insert("status".into(), GridVal::Int(200));
                    resp.insert("headers".into(), GridVal::map(hm));
                    resp.insert("body".into(), GridVal::Str(v.to_json()));
                    GridVal::map(resp).to_json()
                }
                Err(e) => {
                    let mut err = BTreeMap::new();
                    err.insert("ok".into(), GridVal::Bool(false));
                    err.insert("error".into(), GridVal::Str(e));
                    let mut resp = BTreeMap::new();
                    resp.insert("status".into(), GridVal::Int(500));
                    resp.insert("headers".into(), GridVal::map(BTreeMap::new()));
                    resp.insert("body".into(), GridVal::Str(GridVal::map(err).to_json()));
                    GridVal::map(resp).to_json()
                }
            };
            st.last_out = out.into_bytes();
            st.last_out.as_ptr()
        })
    }
    #[no_mangle]
    pub extern "C" fn k12_call_grid(ptr: *const u8, len: usize) -> *const u8 {
        if ptr.is_null() || len == 0 {
            return set_err("empty_call");
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        let Ok(raw) = std::str::from_utf8(slice) else {
            return set_err("bad_utf8");
        };
        let req = match json_parse(raw) {
            Ok(GridVal::Map(m)) => m,
            Ok(_) => return set_err("call_must_be_object"),
            Err(e) => return set_err(&e),
        };
        let gid = req.get("grid").map(|v| v.as_str_owned()).unwrap_or_default();
        let fname = req.get("fn").map(|v| v.as_str_owned()).unwrap_or_default();
        let args = match req.get("args") {
            Some(GridVal::List(xs)) => (**xs).clone(),
            _ => Vec::new(),
        };
        STATE.with(|cell| {
            let mut st = cell.borrow_mut();
            let Some(fab) = st.fab.as_mut() else {
                st.last_out = b"{\"ok\":false,\"error\":\"fabric_not_loaded\"}".to_vec();
                return st.last_out.as_ptr();
            };
            let out = match fab.call_grid(&gid, &fname, &args) {
                Ok(v) => v.to_json(),
                Err(e) => {
                    let mut m = BTreeMap::new();
                    m.insert("ok".into(), GridVal::Bool(false));
                    m.insert("error".into(), GridVal::Str(e));
                    GridVal::map(m).to_json()
                }
            };
            st.last_out = out.into_bytes();
            st.last_out.as_ptr()
        })
    }
    #[no_mangle]
    pub extern "C" fn k12_pack_fabric() -> *const u8 {
        STATE.with(|cell| {
            let mut st = cell.borrow_mut();
            if let Some(fab) = st.fab.as_ref() {
                st.last_out = fab.pack_fabric_public();
            } else {
                st.last_out.clear();
            }
            st.last_out.as_ptr()
        })
    }
}
#[cfg(all(k12_lib, not(target_arch = "wasm32")))]
mod mobile_ffi {
    use std::collections::BTreeMap;
    use std::ffi::{c_char, CStr, CString};
    use std::net::TcpListener;
    use std::path::Path;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::{Mutex, OnceLock};
    use crate::host;
    use crate::vm::{json_parse, GridFabric, GridVal};
    static FABRIC: OnceLock<Mutex<Option<GridFabric>>> = OnceLock::new();
    static SERVER_PORT: AtomicI32 = AtomicI32::new(0);
    fn fabric_slot() -> &'static Mutex<Option<GridFabric>> {
        FABRIC.get_or_init(|| Mutex::new(None))
    }
    fn to_c_ptr(s: String) -> *mut c_char {
        CString::new(s)
            .unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"nul_byte\"}").unwrap())
            .into_raw()
    }
    fn from_c_str(ptr: *const c_char) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(ptr).to_str().ok().map(|s| s.to_string()) }
    }
    fn err_json(msg: &str) -> String {
        let mut m = BTreeMap::new();
        m.insert("ok".into(), GridVal::Bool(false));
        m.insert("error".into(), GridVal::Str(msg.to_string()));
        GridVal::map(m).to_json()
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_version() -> *const c_char {
        c"k12-pure-v3.8.0-arm64".as_ptr()
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_init(cold_path: *const c_char) -> i32 {
        let Some(p) = from_c_str(cold_path) else {
            return -1;
        };
        match GridFabric::open_cold(Path::new(&p)) {
            Ok(fab) => {
                let count = fab.grids.len() as i32;
                if let Ok(mut guard) = fabric_slot().lock() {
                    *guard = Some(fab);
                }
                count
            }
            Err(_) => -1,
        }
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_start_server(port: u16, cold_path: *const c_char) -> i32 {
        let existing = SERVER_PORT.load(Ordering::SeqCst);
        if existing > 0 {
            return existing;
        }
        let Some(p) = from_c_str(cold_path) else {
            return -1;
        };
        let fab = match GridFabric::open_cold(Path::new(&p)) {
            Ok(f) => f,
            Err(_) => return -1,
        };
        if let Ok(mut guard) = fabric_slot().lock() {
            *guard = Some(fab.clone());
        }
        let listener = match TcpListener::bind(("127.0.0.1", port)) {
            Ok(l) => l,
            Err(_) if port != 0 => match TcpListener::bind(("127.0.0.1", 0)) {
                Ok(l) => l,
                Err(_) => return -1,
            },
            Err(_) => return -1,
        };
        let bound = match listener.local_addr() {
            Ok(a) => a.port() as i32,
            Err(_) => return -1,
        };
        SERVER_PORT.store(bound, Ordering::SeqCst);
        let spawned = std::thread::Builder::new()
            .name("k12-pure-srv".into())
            .spawn(move || {
                host::serve_loop(listener, fab, "plain_local");
                SERVER_PORT.store(0, Ordering::SeqCst);
            });
        if spawned.is_err() {
            SERVER_PORT.store(0, Ordering::SeqCst);
            return -1;
        }
        bound
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_http(req_json: *const c_char) -> *mut c_char {
        let Some(raw) = from_c_str(req_json) else {
            return to_c_ptr("{\"status\":400,\"headers\":{},\"body\":\"{\\\"ok\\\":false,\\\"error\\\":\\\"bad_req\\\"}\"}".into());
        };
        let mut req_map = match json_parse(&raw) {
            Ok(GridVal::Map(m)) => (*m).clone(),
            _ => return to_c_ptr("{\"status\":400,\"headers\":{},\"body\":\"{\\\"ok\\\":false,\\\"error\\\":\\\"bad_json\\\"}\"}".into()),
        };
        req_map.entry("method".into()).or_insert_with(|| GridVal::Str("GET".into()));
        req_map.entry("path".into()).or_insert_with(|| GridVal::Str("/".into()));
        req_map.entry("query".into()).or_insert_with(|| GridVal::Str(String::new()));
        req_map.entry("params".into()).or_insert_with(|| GridVal::map(BTreeMap::new()));
        req_map.entry("headers".into()).or_insert_with(|| GridVal::map(BTreeMap::new()));
        req_map.entry("body".into()).or_insert_with(|| GridVal::Str(String::new()));
        req_map.entry("transport".into()).or_insert_with(|| GridVal::Str("native_local".into()));
        let Ok(mut guard) = fabric_slot().lock() else {
            return to_c_ptr(err_json("lock_error"));
        };
        let Some(fab) = guard.as_mut() else {
            return to_c_ptr("{\"status\":503,\"headers\":{},\"body\":\"{\\\"ok\\\":false,\\\"error\\\":\\\"not_initialized\\\"}\"}".into());
        };
        let _ = fab.refresh_if_stale();
        let out = match fab.call_grid("WB12", "handle-http", &[GridVal::map(req_map)]) {
            Ok(GridVal::Map(m)) => {
                let status = m.get("status").map(|v| v.as_i64()).unwrap_or(200);
                let headers = match m.get("headers") {
                    Some(GridVal::Map(hm)) => GridVal::Map(hm.clone()),
                    _ => GridVal::map(BTreeMap::new()),
                };
                let body = m.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
                let mut resp = BTreeMap::new();
                resp.insert("status".into(), GridVal::Int(status));
                resp.insert("headers".into(), headers);
                resp.insert("body".into(), GridVal::Str(body));
                GridVal::map(resp).to_json()
            }
            Ok(v) => {
                let mut resp = BTreeMap::new();
                resp.insert("status".into(), GridVal::Int(200));
                resp.insert("headers".into(), GridVal::map(BTreeMap::new()));
                resp.insert("body".into(), GridVal::Str(v.to_json()));
                GridVal::map(resp).to_json()
            }
            Err(e) => {
                let mut resp = BTreeMap::new();
                resp.insert("status".into(), GridVal::Int(500));
                resp.insert("headers".into(), GridVal::map(BTreeMap::new()));
                resp.insert("body".into(), GridVal::Str(err_json(&e)));
                GridVal::map(resp).to_json()
            }
        };
        to_c_ptr(out)
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_chat(prompt: *const c_char) -> *mut c_char {
        let p = from_c_str(prompt).unwrap_or_default();
        let Ok(mut guard) = fabric_slot().lock() else {
            return to_c_ptr(err_json("lock_error"));
        };
        let Some(fab) = guard.as_mut() else {
            return to_c_ptr(err_json("not_initialized"));
        };
        let _ = fab.refresh_if_stale();
        let out = match fab.call_grid("NM12", "chat", &[GridVal::Str(p)]) {
            Ok(GridVal::Map(ref m)) => m
                .get("reply")
                .map(|r| r.as_str_owned())
                .unwrap_or_else(|| GridVal::Map(m.clone()).to_json()),
            Ok(v) => v.as_str_owned(),
            Err(e) => err_json(&e),
        };
        to_c_ptr(out)
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_provenance() -> *mut c_char {
        let Ok(mut guard) = fabric_slot().lock() else {
            return to_c_ptr(err_json("lock_error"));
        };
        let Some(fab) = guard.as_mut() else {
            return to_c_ptr(err_json("not_initialized"));
        };
        let out = match fab.call_grid("PV12", "provenance-report", &[]) {
            Ok(v) => v.to_json(),
            Err(e) => err_json(&e),
        };
        to_c_ptr(out)
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_set_fetch_cb(cb: Option<host::NativeFetchCb>) {
        host::set_native_fetch_cb(cb);
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_set_stream_cb(cb: Option<host::NativeStreamCb>) {
        host::set_native_stream_cb(cb);
    }
    #[no_mangle]
    pub extern "C" fn k12_pure_free_str(ptr: *mut c_char) {
        if !ptr.is_null() {
            unsafe {
                drop(CString::from_raw(ptr));
            }
        }
    }
}
#[cfg(not(k12_lib))]
fn parse_cli_arg(s: &str) -> crate::vm::GridVal {
    let t = s.trim();
    if t.starts_with('{') || t.starts_with('[') || (t.starts_with('"') && t.ends_with('"')) {
        if let Ok(v) = crate::vm::json_parse(t) { return v; }
    }
    if t == "null" { crate::vm::GridVal::Null }
    else if t == "true" { crate::vm::GridVal::Bool(true) }
    else if t == "false" { crate::vm::GridVal::Bool(false) }
    else if let Ok(i) = t.parse::<i64>() { crate::vm::GridVal::Int(i) }
    else if let Ok(f) = t.parse::<f64>() { crate::vm::GridVal::Float(f) }
    else { crate::vm::GridVal::Str(t.to_string()) }
}
#[cfg(not(k12_lib))]
fn safe_relpath(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains('\0') {
        return false;
    }
    for part in rel.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            return false;
        }
    }
    true
}
#[cfg(not(k12_lib))]
#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
use crate::vm::{GridFabric, GridVal};
#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
use std::path::Path;

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn mesh_exec_slice(
    fab: &mut GridFabric,
    job_id: &str,
    peer: &str,
    task_type: &str,
    slice_map: &std::collections::BTreeMap<String, GridVal>,
    job_map: &std::collections::BTreeMap<String, GridVal>,
) -> (i64, GridVal, String) {
    let slice_idx = slice_map.get("slice_idx")
        .or_else(|| slice_map.get("slice"))
        .or_else(|| slice_map.get("index"))
        .map(|v| v.as_i64())
        .unwrap_or(0);
    let payload = match task_type {
        "hl12_fit" => fab.call_grid("HL12", "bench-vs-nn12", &[]).unwrap_or_else(|e| {
            let mut m = std::collections::BTreeMap::new();
            m.insert("ok".into(), GridVal::Bool(false));
            m.insert("error".into(), GridVal::Str(e));
            GridVal::map(m)
        }),
        "tir_eval" => fab.call_grid("TIR12", "bench-tir", &[]).unwrap_or_else(|e| {
            let mut m = std::collections::BTreeMap::new();
            m.insert("ok".into(), GridVal::Bool(false));
            m.insert("error".into(), GridVal::Str(e));
            GridVal::map(m)
        }),
        "voice_stt" => {
            let u = slice_map.get("url").or_else(|| job_map.get("url"))
                .map(|v| v.as_str_owned()).unwrap_or_default();
            if u.trim().is_empty() {
                let mut m = std::collections::BTreeMap::new();
                m.insert("ok".into(), GridVal::Bool(false));
                m.insert("error".into(), GridVal::Str("missing_url".into()));
                GridVal::map(m)
            } else {
                let mut req = std::collections::BTreeMap::new();
                req.insert("mode".into(), GridVal::Str("stt".into()));
                req.insert("page_url".into(), GridVal::Str(u));
                req.insert("id".into(), GridVal::Str(format!("mesh_{job_id}_{slice_idx}")));
                let (_, sjson) = crate::voice::clone_voice_with_fabric(&GridVal::map(req).to_json(), fab);
                crate::vm::json_parse(&sjson).unwrap_or(GridVal::Str(sjson))
            }
        }
        _ => {
            let u_start = slice_map.get("u_start").or_else(|| slice_map.get("start")).map(|v| v.as_i64()).unwrap_or(0);
            let domain = job_map.get("domain").map(|v| v.as_i64()).unwrap_or(1_000_000);
            let seed = job_map.get("seed").map(|v| v.as_i64()).unwrap_or(42);
            let dr = fab.call_grid(
                "FP12",
                "draw-batch",
                &[GridVal::Int(u_start), GridVal::Int(8), GridVal::Int(domain), GridVal::Int(seed)],
            );
            let items: Vec<i64> = match dr {
                Ok(GridVal::Map(m)) => m.get("items").or_else(|| m.get("samples"))
                    .and_then(|v| if let GridVal::List(xs) = v { Some(xs.iter().map(|x| x.as_i64()).collect()) } else { None })
                    .unwrap_or_default(),
                Ok(GridVal::List(xs)) => xs.iter().map(|x| x.as_i64()).collect(),
                _ => vec![],
            };
            let sum: i64 = items.iter().copied().sum();
            let mut m = std::collections::BTreeMap::new();
            m.insert("peer".into(), GridVal::Str(peer.to_string()));
            m.insert("samples".into(), GridVal::Int(items.len() as i64));
            m.insert("slice".into(), GridVal::Int(slice_idx));
            m.insert("sum".into(), GridVal::Int(sum));
            GridVal::map(m)
        }
    };
    let key = format!("{job_id}:{peer}:{slice_idx}");
    let digest = fab.call_grid("XS12", "entry-digest", &[GridVal::Str(key), payload.clone()])
        .map(|v| v.as_str_owned())
        .unwrap_or_default();
    (slice_idx, payload, digest)
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn run_mesh_worker(base_url: &str, peer_id: &str, mode: &str, interval_secs: u64, cold_path: &Path) {
    let base = base_url.trim_end_matches('/');
    let mut fab = match GridFabric::open_cold(cold_path) {
        Ok(f) => f,
        Err(e) => { eprintln!("MESH_COLD_ERR: {e}"); std::process::exit(1); }
    };
    loop {
        let _ = fab.refresh_if_stale();
        let mut reg = std::collections::BTreeMap::new();
        reg.insert("peer_id".into(), GridVal::Str(peer_id.to_string()));
        reg.insert("role".into(), GridVal::Str("worker".into()));
        reg.insert("caps".into(), GridVal::list(vec![
            GridVal::Str("fp12".into()), GridVal::Str("xs12".into()),
            GridVal::Str("hl12".into()), GridVal::Str("voice_stt".into()),
            GridVal::Str("tir12".into()), GridVal::Str("k12_local".into()),
        ]));
        reg.insert("persist".into(), GridVal::Bool(true));
        let _ = crate::host::host_http_fetch(&format!("{base}/api/mesh/register"), Some(&GridVal::map(reg).to_json()), Some(&mut fab));

        let open_res = crate::host::host_http_fetch(&format!("{base}/api/mesh/open"), None, Some(&mut fab));
        let jobs: Vec<GridVal> = match open_res {
            GridVal::Map(m) if m.get("ok").map(|v| v.as_bool()).unwrap_or(false) => {
                let body = m.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
                match crate::vm::json_parse(&body) {
                    Ok(GridVal::Map(jm)) => jm.get("jobs")
                        .and_then(|v| if let GridVal::List(xs) = v { Some((**xs).clone()) } else { None })
                        .unwrap_or_default(),
                    _ => vec![],
                }
            }
            _ => vec![],
        };
        let mut done: i64 = 0;
        let open_n = jobs.len() as i64;
        for jv in jobs {
            let GridVal::Map(jmap) = jv else { continue };
            let jid = jmap.get("job_id").map(|v| v.as_str_owned()).unwrap_or_default();
            if jid.is_empty() { continue; }
            let task_type = jmap.get("task_type").map(|v| v.as_str_owned()).unwrap_or_default();
            let mut cl_req = std::collections::BTreeMap::new();
            cl_req.insert("job_id".into(), GridVal::Str(jid.clone()));
            cl_req.insert("peer_id".into(), GridVal::Str(peer_id.to_string()));
            let cl_res = crate::host::host_http_fetch(&format!("{base}/api/mesh/claim"), Some(&GridVal::map(cl_req).to_json()), Some(&mut fab));
            let slice_map = match cl_res {
                GridVal::Map(cm) if cm.get("ok").map(|v| v.as_bool()).unwrap_or(false) => {
                    let cb = cm.get("body").map(|v| v.as_str_owned()).unwrap_or_default();
                    match crate::vm::json_parse(&cb) {
                        Ok(GridVal::Map(pm)) if pm.get("ok").map(|v| v.as_bool()).unwrap_or(false) => {
                            match pm.get("slice") {
                                Some(GridVal::Map(sm)) => (**sm).clone(),
                                _ => continue,
                            }
                        }
                        _ => continue,
                    }
                }
                _ => continue,
            };
            let (slice_idx, payload, digest) = mesh_exec_slice(&mut fab, &jid, peer_id, &task_type, &slice_map, &jmap);
            let mut sub_req = std::collections::BTreeMap::new();
            sub_req.insert("job_id".into(), GridVal::Str(jid.clone()));
            sub_req.insert("peer_id".into(), GridVal::Str(peer_id.to_string()));
            sub_req.insert("slice".into(), GridVal::Int(slice_idx));
            sub_req.insert("payload".into(), payload);
            sub_req.insert("xs12_digest".into(), GridVal::Str(digest.clone()));
            sub_req.insert("persist".into(), GridVal::Bool(true));
            let _ = crate::host::host_http_fetch(&format!("{base}/api/mesh/submit"), Some(&GridVal::map(sub_req).to_json()), Some(&mut fab));
            done += 1;
            println!("{{\"event\":\"mesh_submit\",\"job_id\":{},\"slice\":{},\"seal\":{}}}",
                GridVal::Str(jid).to_json(), slice_idx, GridVal::Str(digest).to_json());
        }
        println!("{{\"ok\":true,\"peer\":{},\"processed\":{},\"open_jobs\":{},\"zero_python\":true}}",
            GridVal::Str(peer_id.to_string()).to_json(), done, open_n);
        if mode == "once" { break; }
        std::thread::sleep(std::time::Duration::from_secs(interval_secs.max(5)));
    }
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn is_meaningful_runtime(v: &crate::vm::GridVal) -> bool {
    use crate::vm::GridVal;
    match v {
        GridVal::Null => false,
        GridVal::Str(s) => {
            let t = s.trim();
            !t.is_empty() && t != "[]" && t != "{}"
        }
        GridVal::List(xs) => !xs.is_empty(),
        GridVal::Map(m) => !m.is_empty(),
        _ => true,
    }
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
pub fn merge_runtime_fabrics(code: &mut crate::vm::GridFabric, live: &mut crate::vm::GridFabric) -> (usize, Vec<String>) {
    let mut pat_count = 0usize;
    let mut preserved = Vec::new();
    let pat_ids: Vec<String> = live.grids.keys().filter(|k| k.starts_with("PAT_")).cloned().collect();
    for id in pat_ids {
        if !code.grids.contains_key(&id) {
            if let Some(cap) = live.grids.get(&id) {
                code.grids.insert(id, cap.clone());
                pat_count += 1;
            }
        }
    }
    let rules: &[(&str, &[&str])] = &[
        ("SL12", &["episodic_bank", "night_journal"]),
        ("TR12_REGIME", &["paper_ledger"]),
        ("TR12_CARRY", &["ledger"]),
        ("CT12", &["active_epoch", "epochs", "staged_crafts", "epoch_journal", "installed"]),
        ("LB12", &["curriculum_tier", "tier_history", "last_receipt"]),
        ("MS12_PEER", &["peers", "jobs"]),
        ("LN12", &["custom_meanings", "query_bank"]),
        ("MC12", &["require_lease", "lease_secret"]),
        ("NIGHT12_REEL", &["seeds"]),
        ("PROXY12", &["misses", "learned_rules"]),
        ("HIST12", &["events", "scars", "trajectories"]),
        ("NN12", &["W1", "b1", "W2", "b2", "boot_state", "boot_metrics"]),
        ("MEM12", &["learned_concepts", "evo_stats"]),
        ("LM12", &["trans", "vocab_size", "trained_docs"]),
        ("GIT12", &["branches", "commits", "trees"]),
        ("AD12", &["receipts"]),
        ("KV12", &["cached_hex", "cached_sha"]),
        ("S3D12_REN", &["cached_hex", "cached_sha"]),
    ];
    for (gid, keys) in rules {
        if !code.grids.contains_key(*gid) || !live.grids.contains_key(*gid) { continue; }
        let _ = code.ensure_compiled(gid);
        let _ = live.ensure_compiled(gid);
        let Some(live_data) = live.grids.get(*gid).map(|g| g.data.clone()) else { continue; };
        let Some(cg) = code.grids.get_mut(*gid) else { continue; };
        for k in *keys {
            let Some(lv) = live_data.get(*k) else { continue; };
            if !is_meaningful_runtime(lv) { continue; }
            let allow = match (*gid, *k) {
                ("CT12", "active_epoch") | ("LB12", "curriculum_tier") => {
                    let cv = cg.data.get(*k).map(|v| v.as_i64()).unwrap_or(0);
                    lv.as_i64() > cv
                }
                ("CT12", "epochs") => {
                    let cl = cg.data.get(*k).and_then(|v| if let crate::vm::GridVal::List(xs) = v { Some(xs.len()) } else { None }).unwrap_or(0);
                    let ll = if let crate::vm::GridVal::List(xs) = lv { xs.len() } else { 0 };
                    ll >= cl
                }
                ("MC12", "require_lease") => lv.as_bool(),
                ("MC12", "lease_secret") => !lv.as_str_owned().trim().is_empty(),
                _ => true,
            };
            if allow {
                let mut val = lv.clone();
                if *gid == "CT12" && *k == "epochs" {
                    if let crate::vm::GridVal::List(xs) = &val {
                        let kept: Vec<crate::vm::GridVal> = if xs.len() > 16 {
                            let mut v = Vec::with_capacity(16);
                            v.push(xs[0].clone());
                            v.extend_from_slice(&xs[xs.len().saturating_sub(15)..]);
                            v
                        } else { xs.as_ref().clone() };
                        let mut prev_sha = "e0_genesis".to_string();
                        let compacted: Vec<crate::vm::GridVal> = kept.into_iter().enumerate().map(|(idx, ep)| {
                            if idx == 0 {
                                if let crate::vm::GridVal::Map(m) = &ep {
                                    if let Some(s) = m.get("epoch_sha") {
                                        let sh = s.as_str_owned();
                                        if !sh.is_empty() { prev_sha = sh; }
                                    }
                                }
                                return ep;
                            }
                            if let crate::vm::GridVal::Map(m) = ep {
                                let mut m2 = (*m).clone();
                                if let Some(crate::vm::GridVal::List(cs)) = m.get("crafts") {
                                    if cs.len() > 4 {
                                        m2.insert("crafts".into(), crate::vm::GridVal::list(cs[cs.len() - 4..].to_vec()));
                                    }
                                }
                                m2.insert("parent_sha".into(), crate::vm::GridVal::Str(prev_sha.clone().into()));
                                let craft_shas: Vec<String> = match m2.get("crafts") {
                                    Some(crate::vm::GridVal::List(cs)) => cs.iter().filter_map(|c| {
                                        if let crate::vm::GridVal::Map(cm) = c {
                                            cm.get("craft_sha").map(|v| v.as_str_owned())
                                        } else { None }
                                    }).collect(),
                                    _ => Vec::new(),
                                };
                                let ep_num = m2.get("epoch").map(|v| v.as_i64()).unwrap_or(idx as i64);
                                let base_sha = m2.get("base_sha").map(|v| v.as_str_owned()).unwrap_or_default();
                                let reason = m2.get("reason").map(|v| v.as_str_owned()).unwrap_or_default();
                                let raw = format!("{}:{}:{}:{}:{}", ep_num, prev_sha, base_sha, craft_shas.join(","), reason);
                                let new_sha = crate::vm::sha256_hex(&raw)[..16].to_string();
                                m2.insert("epoch_sha".into(), crate::vm::GridVal::Str(new_sha.clone().into()));
                                prev_sha = new_sha;
                                crate::vm::GridVal::map(m2)
                            } else { ep }
                        }).collect();
                        val = crate::vm::GridVal::list(compacted);
                    }
                } else if *gid == "CT12" && *k == "epoch_journal" {
                    if let crate::vm::GridVal::List(xs) = &val {
                        if xs.len() > 32 {
                            val = crate::vm::GridVal::list(xs[xs.len() - 32..].to_vec());
                        }
                    }
                }
                cg.data.insert((*k).to_string(), val);
                preserved.push(format!("{gid}.{k}"));
            }
        }
        if *gid == "CT12" {
            let ep_len = cg.data.get("epochs").and_then(|v| {
                if let crate::vm::GridVal::List(xs) = v { Some(xs.len()) } else { None }
            }).unwrap_or(0);
            if ep_len > 0 {
                let cur_ae = cg.data.get("active_epoch").map(|v| v.as_i64()).unwrap_or(0);
                if cur_ae >= ep_len as i64 {
                    cg.data.insert("active_epoch".into(), crate::vm::GridVal::Int((ep_len - 1) as i64));
                }
            }
        }
    }
    if code.grids.contains_key("CL12") && live.grids.contains_key("CL12") {
        let _ = code.ensure_compiled("CL12");
        let _ = live.ensure_compiled("CL12");
        let c_docs = code.grids.get("CL12").and_then(|g| g.data.get("doc_count")).map(|v| v.as_i64()).unwrap_or(0);
        let l_docs = live.grids.get("CL12").and_then(|g| g.data.get("doc_count")).map(|v| v.as_i64()).unwrap_or(0);
        if l_docs > c_docs {
            if let Some(ld) = live.grids.get("CL12").map(|g| g.data.clone()) {
                if let Some(cg) = code.grids.get_mut("CL12") {
                    for k in ["entries", "hashes", "hits", "postings", "total_len", "doc_count", "doc_ids", "key_ids", "gaps"] {
                        if let Some(lv) = ld.get(k) {
                            cg.data.insert(k.to_string(), lv.clone());
                        }
                    }
                    preserved.push(format!("CL12.docs({l_docs})"));
                }
            }
        }
    }
    if code.grids.contains_key("CH12") && live.grids.contains_key("CH12") {
        let _ = code.ensure_compiled("CH12");
        let _ = live.ensure_compiled("CH12");
        let c_gen = code.grids.get("CH12").and_then(|g| g.data.get("evo_gen")).map(|v| v.as_i64()).unwrap_or(0);
        let l_gen = live.grids.get("CH12").and_then(|g| g.data.get("evo_gen")).map(|v| v.as_i64()).unwrap_or(0);
        if l_gen > c_gen {
            if let Some(ld) = live.grids.get("CH12").map(|g| g.data.clone()) {
                if let Some(cg) = code.grids.get_mut("CH12") {
                    for k in ["evo_weights", "evo_gen", "evo_steps", "evo_loss"] {
                        if let Some(lv) = ld.get(k) {
                            cg.data.insert(k.to_string(), lv.clone());
                        }
                    }
                    preserved.push(format!("CH12.evo({l_gen})"));
                }
            }
        }
    }
    (pat_count, preserved)
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn lock_sandbox_or_exit(enable: bool, allow_serve: bool) {
    if !enable { return; }
    match crate::sandbox::enter_sandbox(allow_serve) {
        Ok(backend) => {
            eprintln!(
                "[k12] SANDBOX ACTIVE ({backend}, ephemeral=true, disk=off, net=off, exec=off, loopback_serve={allow_serve}, self_escalation=impossible) | Graduate (human only): restart without --sandbox"
            );
        }
        Err(e) => {
            eprintln!("SANDBOX_ERR (fail-closed): {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn print_promote_guide() {
    println!(
        "K12 Trust Ladder (human operator only — K12 cannot self-escalate):\n\
  Tier 0 (Zero native binary / 100% browser or WASI):  k12_vm.wasm (1 host import: now_secs)\n\
  Tier 1 (Kernel-sandboxed native, ephemeral RAM):     k12_pure --sandbox --mcp ./k12_cold.k12f\n\
                                                       k12_pure --sandbox --serve 8092 ./k12_cold.k12f\n\
  Tier 2 (Full permissions + fail-closed MC12 leases):\n\
    1) Stop this sandboxed process (Ctrl+C)\n\
    2) Set a strong lease secret:\n\
       k12_pure --call MC12 set-lease-mode true \"<strong-secret>\" --cold ./k12_cold.k12f\n\
    3) Restart without --sandbox:\n\
       k12_pure --mcp ./k12_cold.k12f   (or --serve 8092 ./k12_cold.k12f)\n\
    4) Mint scoped leases when needed:\n\
       k12_pure --call SG12 issue-lease \"<strong-secret>\" 9 3600 --cold ./k12_cold.k12f\n\
  Local trusted dev only (in-memory lease bypass, warns on stderr):\n\
       k12_pure --mcp --unsafe-no-lease ./k12_cold.k12f"
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn extract_proxy_prompt(body: &str) -> (String, bool, bool) {
    let Ok(crate::vm::GridVal::Map(root)) = crate::vm::json_parse(body) else {
        return (String::new(), false, false);
    };
    let is_stream = root.get("stream").map(|v| v.as_bool()).unwrap_or(false);
    let Some(crate::vm::GridVal::List(msgs)) = root.get("messages") else {
        return (String::new(), is_stream, false);
    };
    let mut last_user: Option<&std::collections::BTreeMap<String, crate::vm::GridVal>> = None;
    for m in msgs.iter().rev() {
        if let crate::vm::GridVal::Map(mm) = m {
            if mm.get("role").map(|r| r.as_str_owned()).as_deref() == Some("user") {
                last_user = Some(mm);
                break;
            }
        }
    }
    let Some(um) = last_user else {
        return (String::new(), is_stream, false);
    };
    let Some(content) = um.get("content") else {
        return (String::new(), is_stream, false);
    };
    match content {
        crate::vm::GridVal::Str(s) => (s.clone(), is_stream, false),
        crate::vm::GridVal::List(blocks) => {
            let mut texts = Vec::new();
            let mut skip = false;
            for b in blocks.iter() {
                if let crate::vm::GridVal::Map(bm) = b {
                    let btype = bm.get("type").map(|t| t.as_str_owned()).unwrap_or_default();
                    if matches!(btype.as_str(), "tool_result" | "image" | "image_url" | "document") {
                        skip = true;
                    } else if btype == "text" {
                        if let Some(t) = bm.get("text").map(|v| v.as_str_owned()) {
                            if !t.is_empty() { texts.push(t); }
                        }
                    }
                }
            }
            (texts.join("\n"), is_stream, skip)
        }
        _ => (String::new(), is_stream, false),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn format_k12_sse(is_anthropic: bool, answer: &str) -> String {
    let q = crate::vm::GridVal::Str(answer.to_string()).to_json();
    if is_anthropic {
        format!(
            "event: message_start\ndata: {{\"type\":\"message_start\",\"message\":{{\"id\":\"msg_k12\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"k12-zero-token\",\"content\":[],\"usage\":{{\"input_tokens\":0,\"output_tokens\":0}}}}}}\n\n\
             event: content_block_start\ndata: {{\"type\":\"content_block_start\",\"index\":0,\"content_block\":{{\"type\":\"text\",\"text\":\"\"}}}}\n\n\
             event: content_block_delta\ndata: {{\"type\":\"content_block_delta\",\"index\":0,\"delta\":{{\"type\":\"text_delta\",\"text\":{q}}}}}\n\n\
             event: content_block_stop\ndata: {{\"type\":\"content_block_stop\",\"index\":0}}\n\n\
             event: message_delta\ndata: {{\"type\":\"message_delta\",\"delta\":{{\"stop_reason\":\"end_turn\",\"stop_sequence\":null}},\"usage\":{{\"output_tokens\":0}}}}\n\n\
             event: message_stop\ndata: {{\"type\":\"message_stop\"}}\n\n"
        )
    } else {
        format!(
            "data: {{\"id\":\"chatcmpl-k12\",\"object\":\"chat.completion.chunk\",\"model\":\"k12-zero-token\",\"choices\":[{{\"index\":0,\"delta\":{{\"role\":\"assistant\",\"content\":{q}}},\"finish_reason\":null}}]}}\n\n\
             data: {{\"id\":\"chatcmpl-k12\",\"object\":\"chat.completion.chunk\",\"model\":\"k12-zero-token\",\"choices\":[{{\"index\":0,\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n\
             data: [DONE]\n\n"
        )
    }
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn read_http_request(rd: &mut std::io::BufReader<std::net::TcpStream>) -> Option<(String, String, Vec<(String, String)>, Vec<u8>)> {
    use std::io::{BufRead, Read};
    let mut rl = String::new();
    if rd.read_line(&mut rl).unwrap_or(0) == 0 { return None; }
    let pts: Vec<&str> = rl.split_whitespace().collect();
    if pts.len() < 2 { return None; }
    let (meth, path) = (pts[0].to_string(), pts[1].to_string());
    let mut headers = Vec::new();
    let mut clen = 0usize;
    let mut chunked = false;
    let mut line = String::new();
    loop {
        line.clear();
        if rd.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() { break; }
        if let Some((k, v)) = line.split_once(':') {
            let ks = k.trim().to_string();
            let vs = v.trim().to_string();
            let kl = ks.to_ascii_lowercase();
            if kl == "content-length" {
                clen = vs.parse::<usize>().unwrap_or(0).min(4 * 1024 * 1024);
            } else if kl == "transfer-encoding" && vs.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
            headers.push((ks, vs));
        }
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            line.clear();
            if rd.read_line(&mut line).unwrap_or(0) == 0 { break; }
            let sz_hex = line.trim().split(';').next().unwrap_or("0");
            let Ok(sz) = usize::from_str_radix(sz_hex, 16) else { break };
            if sz == 0 {
                let mut tr = String::new();
                let _ = rd.read_line(&mut tr);
                break;
            }
            if body.len().saturating_add(sz) > 4 * 1024 * 1024 { break; }
            let mut chunk = vec![0u8; sz];
            if rd.read_exact(&mut chunk).is_err() { break; }
            body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            let _ = rd.read_exact(&mut crlf);
        }
    } else if clen > 0 {
        body.resize(clen, 0u8);
        let _ = rd.read_exact(&mut body);
    }
    Some((meth, path, headers, body))
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn proxy_forward_curl(
    upstream: &str,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
    is_stream: bool,
    mut client: std::net::TcpStream,
) {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    let url = format!("{}{}", upstream.trim_end_matches('/'), path);
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "--no-buffer", "-X", method, "--max-time", "120", "--proto", "=http,https", "--proto-redir", "=http,https"]);
    for (k, v) in headers {
        let kl = k.to_ascii_lowercase();
        if matches!(kl.as_str(), "authorization" | "x-api-key" | "anthropic-version" | "anthropic-beta" | "content-type" | "openai-organization" | "openai-project" | "accept") {
            if !k.contains(['\r', '\n', '\0']) && !v.contains(['\r', '\n', '\0']) {
                cmd.arg("-H").arg(format!("{k}: {v}"));
            }
        }
    }
    if !is_stream {
        cmd.args(["-w", "\n__K12_HTTP_CODE__%{http_code}"]);
    }
    if !body.is_empty() && method != "GET" {
        cmd.args(["--data-binary", "@-"]).stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.arg("--").arg(&url).stdout(Stdio::piped()).stderr(Stdio::piped());
    let Ok(mut child) = cmd.spawn() else {
        let err = "{\"ok\":false,\"error\":\"upstream_spawn_failed\"}";
        let _ = write!(client, "HTTP/1.1 502 Bad Gateway\r\nContent-Type: application/json\r\nX-K12-Route: UPSTREAM_ERR\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err}", err.len());
        return;
    };
    if !body.is_empty() && method != "GET" {
        if let Some(mut si) = child.stdin.take() {
            let _ = si.write_all(body);
        }
    }
    if is_stream {
        let _ = write!(client, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nX-K12-Route: UPSTREAM\r\nConnection: close\r\n\r\n");
        let _ = client.flush();
        if let Some(mut so) = child.stdout.take() {
            let mut buf = [0u8; 4096];
            while let Ok(n) = so.read(&mut buf) {
                if n == 0 { break; }
                if client.write_all(&buf[..n]).is_err() { break; }
                let _ = client.flush();
            }
        }
        let _ = child.wait();
    } else {
        match child.wait_with_output() {
            Ok(out) => {
                let raw = String::from_utf8_lossy(&out.stdout);
                let (resp_b, code) = if let Some((b, c)) = raw.rsplit_once("\n__K12_HTTP_CODE__") {
                    (b, c.trim().parse::<u16>().unwrap_or(502))
                } else if !out.status.success() {
                    let e = "{\"ok\":false,\"error\":\"upstream_connect_failed\"}";
                    let _ = write!(client, "HTTP/1.1 502 Bad Gateway\r\nContent-Type: application/json\r\nX-K12-Route: UPSTREAM_ERR\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{e}", e.len());
                    return;
                } else {
                    (raw.as_ref(), 200u16)
                };
                let reason = match code { 200 => "OK", 201 => "Created", 400 => "Bad Request", 401 => "Unauthorized", 402 => "Payment Required", 403 => "Forbidden", 404 => "Not Found", 429 => "Too Many Requests", 500 => "Internal Server Error", _ => "OK" };
                let _ = write!(client, "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nX-K12-Route: UPSTREAM\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_b}", resp_b.len());
            }
            Err(_) => {
                let err = "{\"ok\":false,\"error\":\"upstream_wait_failed\"}";
                let _ = write!(client, "HTTP/1.1 502 Bad Gateway\r\nContent-Type: application/json\r\nX-K12-Route: UPSTREAM_ERR\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err}", err.len());
            }
        }
    }
}

#[cfg(all(unix, not(any(k12_lib, target_arch = "wasm32"))))]
const MCP_LIST_CHANGED_NOTE: &str = "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/tools/list_changed\"}\n";

#[cfg(all(unix, not(any(k12_lib, target_arch = "wasm32"))))]
fn exe_file_sig(p: &std::path::Path) -> Option<(u64, u128, u64)> {
    use std::os::unix::fs::MetadataExt;
    let md = std::fs::metadata(p).ok()?;
    let mtime = md.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some((md.ino(), mtime, md.len()))
}

#[cfg(all(unix, not(any(k12_lib, target_arch = "wasm32"))))]
fn maybe_self_exec_mcp(exe_path: &std::path::Path, boot_sig: Option<(u64, u128, u64)>, pending_line: &str) {
    use std::os::unix::process::CommandExt;
    if crate::sandbox::is_sandboxed() { return; }
    let Some(bs) = boot_sig else { return };
    let Some(cs) = exe_file_sig(exe_path) else { return };
    if cs == bs || cs.2 <= 65536 { return; }
    eprintln!("[k12] binary updated on disk -> self-exec hot-swap");
    let mut cmd = std::process::Command::new(exe_path);
    cmd.args(std::env::args_os().skip(1));
    cmd.env("K12_MCP_PENDING_LINE", pending_line);
    let err = cmd.exec();
    eprintln!("[k12] self-exec failed (continuing with current binary): {err}");
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn replicate_cold_native(cold: &std::path::Path, verified_sha: Option<&str>) -> String {
    use std::fs;
    use std::path::PathBuf;
    let raw = match fs::read(cold) {
        Ok(b) => b,
        Err(e) => return format!("{{\"ok\":false,\"error\":\"read:{}\"}}", e.to_string().replace('"', "\\\"")),
    };
    let sha = crate::vm::sha256_bytes_hex(&raw);
    let mut fab = match crate::vm::GridFabric::load_fabric(&raw) {
        Ok(f) => f,
        Err(e) => return format!("{{\"ok\":false,\"error\":\"load:{}\"}}", e.replace('"', "\\\"")),
    };
    let verify_skipped = verified_sha == Some(sha.as_str());
    let (grids, passed) = if verify_skipped {
        (fab.grids.len(), 0usize)
    } else {
        let rep = fab.verify_all();
        if !rep.ok {
            return format!("{{\"ok\":false,\"error\":\"verify_failed\",\"failed\":{}}}", rep.failed);
        }
        (rep.grids, rep.passed)
    };
    let mut copied: Vec<String> = Vec::new();
    let atomic_copy = |dst: &std::path::Path| -> bool {
        if let Some(par) = dst.parent() { let _ = fs::create_dir_all(par); }
        let tmp = PathBuf::from(format!("{}.tmp", dst.display()));
        if fs::write(&tmp, &raw).is_ok() && fs::rename(&tmp, dst).is_ok() { true }
        else { let _ = fs::remove_file(&tmp); false }
    };
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let fold_snap = |dir: &std::path::Path, keep: usize| {
        let _ = fs::create_dir_all(dir);
        let mut snaps: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dir)
            .into_iter().flatten().flatten()
            .filter_map(|e| {
                let p = e.path();
                let n = p.file_name()?.to_str()?;
                if n.starts_with("k12_") && n.ends_with(".k12f") {
                    Some((e.metadata().ok()?.modified().ok()?, p))
                } else { None }
            }).collect();
        snaps.sort_by(|a, b| b.0.cmp(&a.0));
        let same = snaps.first().and_then(|(_, p)| fs::read(p).ok()).map(|b| crate::vm::sha256_bytes_hex(&b) == sha).unwrap_or(false);
        if !same {
            let sp = dir.join(format!("k12_nat_{ts}.k12f"));
            let _ = atomic_copy(&sp);
            snaps.insert(0, (std::time::SystemTime::now(), sp));
        }
        for (_, old) in snaps.into_iter().skip(keep) { let _ = fs::remove_file(old); }
    };
    if let Ok(home) = std::env::var("HOME") {
        let k12_home = PathBuf::from(&home).join("k12");
        if k12_home.exists() {
            let dst = k12_home.join("k12_cold.k12f");
            if atomic_copy(&dst) {
                fold_snap(&k12_home.join("snapshots"), 2);
                copied.push(format!("\"{}\"", dst.display()));
            }
        }
        let ic = PathBuf::from(&home).join("Library/Mobile Documents/com~apple~CloudDocs/K12_Vault");
        if ic.exists() {
            let dst = ic.join("k12_cold.k12f");
            if atomic_copy(&dst) {
                fold_snap(&ic.join("snapshots"), 2);
                copied.push(format!("\"{}\"", dst.display()));
            }
        }
    }
    format!(
        "{{\"ok\":true,\"bytes\":{},\"grids\":{grids},\"passed\":{passed},\"verify_skipped\":{verify_skipped},\"sha256\":\"{sha}\",\"copied\":[{}]}}",
        raw.len(), copied.join(",")
    )
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn timings_top_json(timings: &[(String, u64)], limit: usize) -> String {
    let items: Vec<String> = timings.iter().take(limit).map(|(g, ms)| format!("[\"{g}\",{ms}]")).collect();
    format!("[{}]", items.join(","))
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn run_rustc_rebuild(src_path: &std::path::Path, out_path: &std::path::Path, zero_ort: bool, opt_lvl: &str, lto: &str) -> Result<(u64, u64), String> {
    let t0 = std::time::Instant::now();
    if let Some(par) = out_path.parent() {
        let _ = std::fs::create_dir_all(par);
    }
    let tmp_out = std::path::PathBuf::from(format!("{}.{}.new", out_path.display(), std::process::id()));
    let mut rustc_bin = std::path::PathBuf::from("rustc");
    if let Ok(home) = std::env::var("HOME") {
        let hc = std::path::PathBuf::from(home).join(".cargo/bin/rustc");
        if hc.exists() && std::process::Command::new("rustc").arg("--version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_err() {
            rustc_bin = hc;
        }
    }
    if std::path::Path::new("/root/.cargo/bin/rustc").exists() && std::process::Command::new(&rustc_bin).arg("--version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_err() {
        rustc_bin = std::path::PathBuf::from("/root/.cargo/bin/rustc");
    }
    let cgu = if lto == "fat" { "1" } else { "4" };
    let mut cmd = std::process::Command::new(&rustc_bin);
    cmd.args([
        "--edition=2021",
        "-C", &format!("opt-level={opt_lvl}"),
        "-C", &format!("lto={lto}"),
        "-C", &format!("codegen-units={cgu}"),
        "-C", "panic=abort",
        "-C", "strip=symbols",
    ]);
    if cfg!(target_os = "macos") {
        cmd.args(["-C", "link-arg=-Wl,-dead_strip"]);
    }
    if zero_ort {
        cmd.args(["--cfg", "k12_zero_ort"]);
    }
    cmd.arg(src_path).arg("-o").arg(&tmp_out);
    let st = cmd.status().map_err(|e| format!("rustc spawn failed: {e}"))?;
    if !st.success() {
        let _ = std::fs::remove_file(&tmp_out);
        return Err(format!("rustc exited {st}"));
    }
    if let Err(e) = std::fs::rename(&tmp_out, out_path) {
        let _ = std::fs::remove_file(&tmp_out);
        return Err(format!("rename failed: {e}"));
    }
    let sz = std::fs::metadata(out_path).map(|m| m.len()).unwrap_or(0);
    Ok((sz, t0.elapsed().as_millis() as u64))
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn compute_dirty_grids(fab: &crate::vm::GridFabric, base_cold: &std::path::Path) -> Result<Vec<String>, String> {
    let base_raw = std::fs::read(base_cold).map_err(|e| format!("read base {}: {e}", base_cold.display()))?;
    let base = crate::vm::GridFabric::load_fabric(&base_raw)?;
    let mut changed = Vec::new();
    for (id, cap) in &fab.grids {
        match base.grids.get(id) {
            Some(bg) if bg.sha256 == cap.sha256 => {}
            _ => changed.push(id.clone()),
        }
    }
    Ok(changed)
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn expand_affected_grids(fab: &mut crate::vm::GridFabric, changed: &[String]) -> Vec<String> {
    if changed.is_empty() { return Vec::new(); }
    let csv = changed.join(",");
    if let Ok(crate::vm::GridVal::Map(m)) = fab.call_grid("QA12", "affected-grids", &[crate::vm::GridVal::Str(csv)]) {
        if let Some(crate::vm::GridVal::List(xs)) = m.get("affected") {
            let out: Vec<String> = xs.iter().map(|v| v.as_str_owned()).filter(|s| !s.is_empty()).collect();
            if !out.is_empty() { return out; }
        }
    }
    changed.to_vec()
}

#[cfg(not(any(k12_lib, target_arch = "wasm32")))]
fn main() {
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use crate::host::{default_cold_path, handle_http_io, serve_loop, serve_with_tls_plugin};
    use crate::vm::{GridFabric, GridVal};
    let raw_args: Vec<String> = std::env::args().collect();
    let req_sandbox = raw_args.iter().skip(1).any(|a| a == "--sandbox");
    let req_ephemeral = raw_args.iter().skip(1).any(|a| a == "--ephemeral");
    if req_ephemeral {
        crate::sandbox::enable_ephemeral_only();
    }
    let mut args: Vec<String> = Vec::with_capacity(raw_args.len());
    if let Some(a0) = raw_args.first() { args.push(a0.clone()); }
    for a in raw_args.iter().skip(1) {
        if a == "--sandbox" || a == "--ephemeral" { continue; }
        args.push(a.clone());
    }
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("--verify-all");
    match cmd {
        "--sandbox-self-test" => {
            let (ok, rep) = crate::sandbox::run_sandbox_self_test();
            println!("{rep}");
            if !ok { std::process::exit(1); }
        }
        "--promote-guide" => {
            print_promote_guide();
        }
        "--hw-probe" => {
            lock_sandbox_or_exit(req_sandbox, false);
            println!("{{\"probe\":{},\"simd_bench\":{},\"amx_bench\":{},\"spec_bench\":{},\"jit_bench\":{}}}", crate::vt_abi::hw_probe_json(), crate::llm::bench_simd_q4_i8(), crate::vt_abi::bench_amx_sgemm(), crate::llm::bench_speculative_ngram(), crate::vt_abi::bench_jit_native());
        }
        "--jit-exec" => {
            let (mut cold, mut pos, mut i) = (default_cold_path(), Vec::new(), 2usize);
            while i < args.len() { if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; } pos.push(args[i].clone()); i += 1; }
            if pos.len() < 3 { eprintln!("Usage: k12_pure --jit-exec <rust_src> <a> <b> [--cold <file>]"); std::process::exit(2); }
            let mut fab = GridFabric::open_cold(&cold).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1); });
            lock_sandbox_or_exit(req_sandbox, false);
            let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" };
            let (a, b): (i64, i64) = (pos[1].parse().unwrap_or(0), pos[2].parse().unwrap_or(0));
            let res = fab.call_grid("RS12_NAT", "compile-native", &[GridVal::Str(pos[0].clone()), GridVal::Str(arch.into())]).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1); });
            let GridVal::Map(m) = res else { eprintln!("JIT_BAD_RESP"); std::process::exit(1); };
            if !m.get("safe_sandbox").map(|v| v.as_bool()).unwrap_or(false) { eprintln!("JIT_REJECTED_UNSAFE"); std::process::exit(1); }
            let hex = m.get("hex").map(|v| v.as_str_owned()).unwrap_or_default();
            let code: Vec<u8> = (0..hex.len()/2).filter_map(|k| u8::from_str_radix(&hex[k*2..k*2+2], 16).ok()).collect();
            match crate::vt_abi::jit_exec_i64_2(&code, a, b) {
                Ok(out) => println!("{{\"ok\":true,\"arch\":\"{arch}\",\"hex\":\"{hex}\",\"a\":{a},\"b\":{b},\"result\":{out},\"native_jit\":true}}"),
                Err(e) => { eprintln!("{{\"ok\":false,\"error\":\"{e}\"}}"); std::process::exit(1); }
            }
        }
        "--proxy" => {
            let (mut cold, mut up, mut port, mut i) = (default_cold_path(), String::new(), 8080u16, 2usize);
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--upstream" && i + 1 < args.len() { up = args[i+1].clone(); i += 2; continue; }
                if let Ok(p) = args[i].parse::<u16>() { port = p; }
                i += 1;
            }
            let mut fab = GridFabric::open_cold(&cold).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1); });
            lock_sandbox_or_exit(req_sandbox, true);
            let lis = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| { eprintln!("PROXY_BIND:{e}"); std::process::exit(1); });
            eprintln!("[k12] zero-token proxy on http://127.0.0.1:{port} upstream={}", if up.is_empty() { "local-api12" } else { &up });
            for st in lis.incoming().flatten() {
                let _ = fab.refresh_if_stale();
                let Ok(cl) = st.try_clone() else { continue };
                let mut rd = std::io::BufReader::new(cl);
                let Some((meth, path, headers, body)) = read_http_request(&mut rd) else { continue };
                let bstr = String::from_utf8_lossy(&body).to_string();
                let mut w = st;
                let (st_c, ct, xrt, resp_b) = if meth == "GET" && path == "/api/proxy/stats" {
                    let st_v = fab.call_grid("PROXY12", "status", &[]).ok();
                    let pm_v = fab.call_grid("PROXY12", "promote-candidates", &[]).ok();
                    let mut out_m = match st_v { Some(GridVal::Map(m)) => m.as_ref().clone(), _ => std::collections::BTreeMap::new() };
                    if let Some(pm) = pm_v { out_m.insert("promote_candidates".into(), pm); }
                    (200, "application/json", "PROXY12", GridVal::map(out_m).to_json())
                } else if meth == "GET" && path == "/api/metrics/live" {
                    (200, "application/json", "MET12", fab.call_grid("MET12", "live-metrics", &[]).map(|v| v.to_json()).unwrap_or_else(|_| "{\"ok\":false}".into()))
                } else if meth == "POST" && path == "/api/agent/batch" {
                    let req_v = crate::vm::json_parse(&bstr).unwrap_or(GridVal::Null);
                    match fab.call_grid("A2A12", "batch-offload", &[req_v]) {
                        Ok(GridVal::Map(m)) => {
                            let code = m.get("status").map(|v| v.as_i64() as u16).unwrap_or(200);
                            (code, "application/json", "A2A12", GridVal::Map(m).to_json())
                        }
                        Ok(o) => (200, "application/json", "A2A12", o.to_json()),
                        Err(e) => (500, "application/json", "A2A12", format!("{{\"ok\":false,\"error\":{}}}", GridVal::Str(e).to_json())),
                    }
                } else if meth == "GET" && path == "/v1/models" {
                    if !up.is_empty() && !crate::sandbox::is_sandboxed() {
                        proxy_forward_curl(&up, &meth, &path, &headers, &[], false, w);
                        continue;
                    } else {
                        let r = fab.call_grid("API12_V1", "handle", &[GridVal::Str(meth.into()), GridVal::Str(path.into()), GridVal::Str(bstr)]).ok();
                        (200, "application/json", "API12_LOCAL", r.and_then(|v| match v { GridVal::Map(mm) => mm.get("body").map(|b| b.as_str_owned()), _ => None }).unwrap_or_default())
                    }
                } else if meth == "POST" && (path == "/v1/chat/completions" || path == "/v1/messages") {
                    let is_anth = path == "/v1/messages";
                    let (msg, is_stream, skip_ic) = extract_proxy_prompt(&bstr);
                    let ic = if !skip_ic && !msg.is_empty() {
                        fab.call_grid("PROXY12", "try-intercept", &[GridVal::Str(msg.clone())]).ok()
                    } else { None };
                    if let Some(GridVal::Map(im)) = ic.filter(|v| match v { GridVal::Map(mm) => mm.get("intercepted").map(|b| b.as_bool()).unwrap_or(false), _ => false }) {
                        let ans = im.get("answer").map(|v| v.as_str_owned()).unwrap_or_default();
                        let rt = im.get("route").map(|v| v.as_str_owned()).unwrap_or_else(|| "K12".into());
                        let sv = im.get("est_tokens_saved").map(|v| v.as_i64()).unwrap_or(0);
                        let _ = fab.call_grid("PROXY12", "record-hit", &[GridVal::Str(rt), GridVal::Int(sv), GridVal::Bool(false)]);
                        if is_stream {
                            (200, "text/event-stream", "K12_ZERO_TOKEN", format_k12_sse(is_anth, &ans))
                        } else {
                            let jb = if is_anth {
                                format!("{{\"id\":\"k12-p\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":{}}}],\"stop_reason\":\"end_turn\",\"usage\":{{\"input_tokens\":0,\"output_tokens\":0}}}}", GridVal::Str(ans).to_json())
                            } else {
                                format!("{{\"id\":\"k12-p\",\"object\":\"chat.completion\",\"choices\":[{{\"index\":0,\"message\":{{\"role\":\"assistant\",\"content\":{}}},\"finish_reason\":\"stop\"}}],\"usage\":{{\"prompt_tokens\":0,\"completion_tokens\":0,\"total_tokens\":0}}}}", GridVal::Str(ans).to_json())
                            };
                            (200, "application/json", "K12_ZERO_TOKEN", jb)
                        }
                    } else {
                        let _ = fab.call_grid("PROXY12", "record-hit", &[GridVal::Str("upstream_needed".into()), GridVal::Int(0), GridVal::Bool(false)]);
                        if !skip_ic && !msg.is_empty() {
                            let _ = fab.call_grid("PROXY12", "record-miss", &[GridVal::Str(msg), GridVal::Bool(false)]);
                        }
                        if !up.is_empty() && !crate::sandbox::is_sandboxed() {
                            proxy_forward_curl(&up, &meth, &path, &headers, &body, is_stream, w);
                            continue;
                        } else {
                            let r = fab.call_grid("API12_V1", "handle", &[GridVal::Str(meth.into()), GridVal::Str(path.into()), GridVal::Str(bstr)]).ok();
                            (200, "application/json", "API12_LOCAL", r.and_then(|v| match v { GridVal::Map(mm) => mm.get("body").map(|b| b.as_str_owned()), _ => None }).unwrap_or_default())
                        }
                    }
                } else { (404, "application/json", "NONE", "{\"ok\":false,\"error\":\"not_found\"}".into()) };
                let cc = if ct == "text/event-stream" { "Cache-Control: no-cache\r\n" } else { "" };
                let reason = match st_c { 200 => "OK", 400 => "Bad Request", 402 => "Payment Required", 404 => "Not Found", 500 => "Internal Server Error", _ => "OK" };
                let _ = std::io::Write::write_all(&mut w, format!("HTTP/1.1 {st_c} {reason}\r\nContent-Type: {ct}\r\n{cc}X-K12-Route: {xrt}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_b}", resp_b.len()).as_bytes());
            }
        }
        "--try" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let _ = std::thread::available_parallelism();
            lock_sandbox_or_exit(true, false);
            let rep = fab.verify_all();
            println!("{{\"ok\":{},\"runtime\":\"k12-pure-v3.8.0\",\"grids\":{},\"passed\":{},\"failed\":{},\"sandbox\":{}}}",
                rep.ok, rep.grids, rep.passed, rep.failed, crate::sandbox::sandbox_status_json());
            println!();
            print_promote_guide();
            if !rep.ok { std::process::exit(1); }
        }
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
        "--pack-public" => {
            let (Some(in_cold), Some(out_cold)) = (args.get(2), args.get(3)) else { eprintln!("Usage: k12_pure --pack-public <in_cold> <out_cold>"); std::process::exit(2); };
            let fab = GridFabric::open_cold(Path::new(in_cold)).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1); });
            let (bytes, out_p) = (fab.pack_fabric_public(), Path::new(out_cold));
            if let Some(p) = out_p.parent().filter(|p| !p.as_os_str().is_empty()) { let _ = fs::create_dir_all(p); }
            let tmp = out_p.with_extension("k12f.pub.tmp");
            if let Err(e) = fs::write(&tmp, &bytes).and_then(|_| fs::rename(&tmp, out_p)) { eprintln!("PACK_PUBLIC_ERR: {e}"); std::process::exit(1); }
            println!("{{\"ok\":true,\"grids\":{},\"bytes\":{}}}", fab.grids.len(), bytes.len());
        }
        "--emit-files" => {
            let (mut cold, mut pos_args, mut i) = (default_cold_path(), Vec::new(), 2usize);
            while i < args.len() { if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; } pos_args.push(args[i].clone()); i += 1; }
            if pos_args.len() < 3 { eprintln!("Usage: k12_pure --emit-files <GRID> <FN> <OUT_DIR> [--cold <file>]"); std::process::exit(2); }
            let mut fab = GridFabric::open_cold(&cold).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1); });
            let GridVal::Map(files) = fab.call_grid(&pos_args[0], &pos_args[1], &[]).unwrap_or_else(|e| { eprintln!("EMIT_CALL_ERR: {e}"); std::process::exit(1); }) else { eprintln!("EMIT_TYPE_ERR"); std::process::exit(1); };
            let (out_dir, mut count) = (Path::new(&pos_args[2]), 0usize);
            for (rel, content) in files.iter() {
                if !safe_relpath(&rel) { eprintln!("EMIT_PATH_ERR: {rel}"); std::process::exit(1); }
                let dest = out_dir.join(&rel);
                if let Some(p) = dest.parent() { if let Err(e) = fs::create_dir_all(p) { eprintln!("EMIT_MKDIR_ERR: {e}"); std::process::exit(1); } }
                if let Err(e) = fs::write(&dest, content.as_str_owned().as_bytes()) { eprintln!("EMIT_WRITE_ERR: {e}"); std::process::exit(1); }
                count += 1;
            }
            println!("{{\"ok\":true,\"files\":{count}}}");
        }
        "--k12" => {
            let sub = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let (mut cold, mut pos, mut i) = (default_cold_path(), Vec::new(), 3usize);
            while i < args.len() { if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; } pos.push(args[i].clone()); i += 1; }
            let hx = |b: &[u8; 32]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
            let die = |m: String| -> ! { eprintln!("{m}"); std::process::exit(1); };
            match sub {
                "pack" if pos.len() >= 2 => {
                    let inp = Path::new(&pos[0]);
                    let (raw, dk, dm, dsp) = if inp.is_dir() {
                        let mut m = std::collections::BTreeMap::new();
                        for e in fs::read_dir(inp).into_iter().flatten().flatten() { if e.path().is_file() { if let Ok(bs) = fs::read(e.path()) { m.insert(e.file_name().to_string_lossy().to_string(), GridVal::Str(crate::vm::b64_encode(&bs))); } } }
                        (GridVal::map(m).to_json().into_bytes(), 12u8, "application/x-k12-bundle", 12u8)
                    } else { let bs = fs::read(inp).unwrap_or_else(|e| die(format!("K12_READ:{e}"))); let (k, _, mm, sp) = crate::vm::k12_kind_for(&pos[0], &bs); (bs, k, mm, sp) };
                    let (kind, sp) = (pos.get(2).and_then(|s| s.parse().ok()).unwrap_or(dk), pos.get(3).and_then(|s| s.parse().ok()).unwrap_or(dsp));
                    let meta = format!("{{\"name\":{},\"mime\":\"{dm}\"}}", GridVal::Str(inp.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()).to_json());
                    let pkg = crate::vm::k12_pack_bytes(&raw, kind, sp, &meta);
                    fs::write(&pos[1], &pkg).unwrap_or_else(|e| die(format!("K12_WRITE:{e}")));
                    println!("{{\"ok\":true,\"kind_id\":{kind},\"kind\":\"{}\",\"sphere\":{sp},\"raw_bytes\":{},\"k12_bytes\":{},\"ratio_x\":{:.2},\"sha256\":\"{}\"}}", crate::vm::k12_kind_name(kind), raw.len(), pkg.len(), raw.len() as f64 / pkg.len().max(1) as f64, hx(&crate::vm::sha256_bytes(&raw)));
                }
                "inspect" if !pos.is_empty() => {
                    let pkg = fs::read(&pos[0]).unwrap_or_else(|e| die(format!("K12_READ:{e}")));
                    let (k, sp, meta, sh, raw) = crate::vm::k12_unpack_bytes(&pkg).unwrap_or_else(|e| die(format!("K12_ERR:{e}")));
                    println!("{{\"ok\":true,\"magic\":\"K12\\\\0\",\"ver\":1,\"kind_id\":{k},\"kind\":\"{}\",\"sphere\":{sp},\"raw_bytes\":{},\"k12_bytes\":{},\"ratio_x\":{:.2},\"sha256\":\"{}\",\"sha256_valid\":true,\"meta\":{meta}}}", crate::vm::k12_kind_name(k), raw.len(), pkg.len(), raw.len() as f64 / pkg.len().max(1) as f64, hx(&sh));
                }
                "unpack" if pos.len() >= 2 => {
                    let pkg = fs::read(&pos[0]).unwrap_or_else(|e| die(format!("K12_READ:{e}")));
                    let (k, _, _, sh, raw) = crate::vm::k12_unpack_bytes(&pkg).unwrap_or_else(|e| die(format!("K12_ERR:{e}")));
                    fs::write(&pos[1], &raw).unwrap_or_else(|e| die(format!("K12_WRITE:{e}")));
                    println!("{{\"ok\":true,\"kind\":\"{}\",\"bytes\":{},\"sha256\":\"{}\"}}", crate::vm::k12_kind_name(k), raw.len(), hx(&sh));
                }
                "load" if !pos.is_empty() => {
                    let pkg = fs::read(&pos[0]).unwrap_or_else(|e| die(format!("K12_READ:{e}")));
                    let (k, sp, _, sh, raw) = crate::vm::k12_unpack_bytes(&pkg).unwrap_or_else(|e| die(format!("K12_ERR:{e}")));
                    if k != 1 { die(format!("K12_ERR: expected kind=1, got {k}")); }
                    let src = String::from_utf8(raw).unwrap_or_else(|_| die("K12_ERR: non_utf8_cell".into()));
                    let gid = src.split('"').nth(1).unwrap_or("").to_string();
                    if gid.is_empty() { die("K12_ERR: missing_grid_id".into()); }
                    let mut fab = GridFabric::open_cold(&cold).unwrap_or_else(|e| die(e));
                    let res = fab.define_grid_atomic(&gid, sp, &src).unwrap_or_else(|e| die(format!("K12_LOAD_ERR:{e}")));
                    fab.save_cold(&cold).unwrap_or_else(|e| die(e));
                    println!("{{\"ok\":true,\"grid\":\"{gid}\",\"sphere\":{sp},\"bytes\":{},\"sha256\":\"{}\",\"res\":{}}}", src.len(), hx(&sh), res.to_json());
                }
                "emit" if pos.len() >= 3 => {
                    let mut fab = GridFabric::open_cold(&cold).unwrap_or_else(|e| die(e));
                    let raw = match fab.call_grid(&pos[0], &pos[1], &[]).unwrap_or_else(|e| die(format!("K12_EMIT_ERR:{e}"))) { GridVal::Str(s) => s.into_bytes(), o => o.to_json().into_bytes() };
                    let (kind, sp) = (pos.get(3).and_then(|s| s.parse().ok()).unwrap_or(12), pos.get(4).and_then(|s| s.parse().ok()).unwrap_or(3));
                    let pkg = crate::vm::k12_pack_bytes(&raw, kind, sp, &format!("{{\"from\":\"{}::{}\"}}", pos[0], pos[1]));
                    fs::write(&pos[2], &pkg).unwrap_or_else(|e| die(format!("K12_WRITE:{e}")));
                    println!("{{\"ok\":true,\"from\":\"{}::{}\",\"kind\":\"{}\",\"raw_bytes\":{},\"k12_bytes\":{},\"sha256\":\"{}\"}}", pos[0], pos[1], crate::vm::k12_kind_name(kind), raw.len(), pkg.len(), hx(&crate::vm::sha256_bytes(&raw)));
                }
                _ => { eprintln!("Usage: k12_pure --k12 <pack|inspect|unpack|load|emit> ... [--cold <file>]"); std::process::exit(2); }
            }
        }
        "--verify-all" => {
            let t0 = std::time::Instant::now();
            let mut p_opt: Option<PathBuf> = None;
            let mut profile = false;
            let mut fast = false;
            let mut do_rep = false;
            for a in args.iter().skip(2) {
                match a.as_str() {
                    "--profile" => profile = true,
                    "--fast" | "--no-reload" => fast = true,
                    "--replicate" => do_rep = true,
                    _ if p_opt.is_none() => p_opt = Some(PathBuf::from(a)),
                    _ => {}
                }
            }
            let p = p_opt.unwrap_or_else(default_cold_path);
            let raw_disk = match fs::read(&p) { Ok(b) => b, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let disk_sha = crate::vm::sha256_bytes_hex(&raw_disk);
            let mut fab = match GridFabric::load_fabric(&raw_disk) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let bc_grids = fab.grids.values().filter(|g| g.compiled).count();
            lock_sandbox_or_exit(req_sandbox, false);
            let rep = fab.verify_all();
            let packed = fab.pack_fabric();
            let mut rel = match GridFabric::load_fabric(&packed) { Ok(r) => r, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let (rel_ok, rel_passed, rel_failed, rel_failures) = if fast {
                (true, rep.passed, 0usize, Vec::new())
            } else {
                let r2 = rel.verify_all();
                (r2.ok, r2.passed, r2.failed, r2.failures)
            };
            let ok = rep.ok && rel_ok;
            let elapsed_ms = t0.elapsed().as_millis() as u64;
            let rep_json = if ok && do_rep {
                replicate_cold_native(&p, Some(&disk_sha))
            } else {
                "null".to_string()
            };
            let prof_frag = if profile {
                format!(",\"slowest_ms\":{}", timings_top_json(&rep.timings_ms, 15))
            } else {
                String::new()
            };
            println!("{{\"ok\":{ok},\"runtime\":\"k12-pure-v3.8.0\",\"k12f_ver\":6,\"grids\":{},\"compiled_bytecode_grids\":{bc_grids},\"blobs\":{},\"passed\":{},\"failed\":{},\"reloaded_passed\":{rel_passed},\"reloaded_failed\":{rel_failed},\"reload_tests_skipped\":{fast},\"raw_total_bytes\":{},\"max_capsule_bytes\":{},\"k12f_bytes\":{},\"elapsed_ms\":{elapsed_ms},\"sha256\":\"{disk_sha}\",\"replicated\":{rep_json}{prof_frag},\"source_lexicon\":{},\"word_lexicon\":{}}}",
                rep.grids, fab.blobs.len(), rep.passed, rep.failed, rep.raw_total_bytes, rep.max_capsule_bytes, packed.len(), fab.lexicon.stats_val().to_json(), fab.word_lexicon.stats_val().to_json());
            if !ok { eprintln!("FAILURES: {:?} {:?}", rep.failures, rel_failures); std::process::exit(1); }
        }
        "--verify-dirty" => {
            let t0 = std::time::Instant::now();
            let mut csv_opt: Option<String> = None;
            let mut base_opt: Option<PathBuf> = None;
            let mut cold_opt: Option<PathBuf> = None;
            let mut profile = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--diff" if i + 1 < args.len() => { base_opt = Some(PathBuf::from(&args[i + 1])); i += 2; }
                    "--profile" => { profile = true; i += 1; }
                    s if base_opt.is_none() && csv_opt.is_none() => { csv_opt = Some(s.to_string()); i += 1; }
                    s if cold_opt.is_none() => { cold_opt = Some(PathBuf::from(s)); i += 1; }
                    _ => { i += 1; }
                }
            }
            if csv_opt.is_none() && base_opt.is_none() {
                eprintln!("Usage: k12_pure --verify-dirty <CSV|--diff base_cold> [cold] [--profile]");
                std::process::exit(2);
            }
            let p = cold_opt.unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let changed: Vec<String> = if let Some(base_p) = base_opt.as_deref() {
                match compute_dirty_grids(&fab, base_p) { Ok(v) => v, Err(e) => { eprintln!("{e}"); std::process::exit(1); } }
            } else {
                csv_opt.unwrap_or_default().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
            };
            if changed.is_empty() {
                let packed = fab.pack_fabric();
                if let Err(e) = GridFabric::load_fabric(&packed) { eprintln!("{e}"); std::process::exit(1); }
                println!("{{\"ok\":true,\"changed\":0,\"affected_count\":0,\"grids\":0,\"passed\":0,\"failed\":0,\"elapsed_ms\":{}}}", t0.elapsed().as_millis());
                return;
            }
            let affected = expand_affected_grids(&mut fab, &changed);
            let rep = fab.verify_grids(&affected);
            let packed = fab.pack_fabric();
            if let Err(e) = GridFabric::load_fabric(&packed) { eprintln!("{e}"); std::process::exit(1); }
            let fj: Vec<String> = rep.failures.iter().map(|s| GridVal::Str(s.clone()).to_json()).collect();
            let prof_frag = if profile {
                format!(",\"slowest_ms\":{}", timings_top_json(&rep.timings_ms, 15))
            } else {
                String::new()
            };
            println!("{{\"ok\":{},\"changed\":{},\"affected_count\":{},\"grids\":{},\"passed\":{},\"failed\":{},\"elapsed_ms\":{}{prof_frag},\"failures\":[{}]}}",
                rep.ok, changed.len(), affected.len(), rep.grids, rep.passed, rep.failed, t0.elapsed().as_millis(), fj.join(","));
            if !rep.ok { std::process::exit(1); }
        }
        "--verify-grids" => {
            let Some(csv) = args.get(2) else { eprintln!("Usage: k12_pure --verify-grids <CSV> [cold]"); std::process::exit(2); };
            let p = args.get(3).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let ids: Vec<String> = csv.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            let rep = fab.verify_grids(&ids);
            let fj: Vec<String> = rep.failures.iter().map(|s| GridVal::Str(s.clone()).to_json()).collect();
            println!("{{\"ok\":{},\"grids\":{},\"passed\":{},\"failed\":{},\"failures\":[{}]}}", rep.ok, rep.grids, rep.passed, rep.failed, fj.join(","));
            if !rep.ok { std::process::exit(1); }
        }
        "--show" | "--source" => {
            let Some(gid) = args.get(2) else { eprintln!("Usage: k12_pure --source <GRID> [cold]"); std::process::exit(2); };
            let p = args.get(3).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let _ = fab.ensure_compiled(gid);
            match fab.grids.get(gid) { Some(g) => println!("{}", g.src), None => { eprintln!("not found: {gid}"); std::process::exit(1); } }
        }
        "--fns" => {
            let Some(gid) = args.get(2) else { eprintln!("Usage: k12_pure --fns <GRID> [cold]"); std::process::exit(2); };
            let p = args.get(3).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let _ = fab.ensure_compiled(gid);
            match fab.grids.get(gid) {
                Some(g) => {
                    let fns: Vec<String> = g.fns.keys().map(|k| format!("\"{k}\"")).collect();
                    println!("{{\"grid\":\"{}\",\"sphere\":{},\"bytes\":{},\"headroom\":{},\"fns\":[{}]}}", g.id, g.sphere, g.bytes, 12000isize - g.bytes as isize, fns.join(","));
                }
                None => { eprintln!("not found: {gid}"); std::process::exit(1); }
            }
        }
        "--blobs" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let tot: usize = fab.blobs.values().map(|v| v.len()).sum();
            let ids: Vec<String> = fab.blobs.keys().map(|k| format!("\"{k}\"")).collect();
            println!("{{\"ok\":true,\"count\":{},\"raw_bytes\":{},\"ids\":[{}]}}", fab.blobs.len(), tot, ids.join(","));
        }
        "--blob-put" => {
            let (Some(id), Some(fpath)) = (args.get(2), args.get(3)) else { eprintln!("Usage: k12_pure --blob-put <ID> <FILE> [cold]"); std::process::exit(2); };
            let p = args.get(4).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let raw = match fs::read(fpath) { Ok(b) => b, Err(e) => { eprintln!("BLOB_READ_ERR: {e}"); std::process::exit(1); } };
            if raw.len() > 12288 { eprintln!("BLOB_ERR: {} > 12288 B", raw.len()); std::process::exit(1); }
            let sz = raw.len();
            fab.blobs.insert(id.clone(), std::sync::Arc::new(raw));
            if let Err(e) = fab.save_cold(&p) { eprintln!("SAVE_ERR: {e}"); std::process::exit(1); }
            println!("{{\"ok\":true,\"id\":\"{id}\",\"bytes\":{sz}}}");
        }
        "--blob-pack-shards" => {
            let (Some(prefix), Some(fpath)) = (args.get(2), args.get(3)) else { eprintln!("Usage: k12_pure --blob-pack-shards <PREFIX> <FILE> [cold]"); std::process::exit(2); };
            let p = args.get(4).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let raw = match fs::read(fpath) { Ok(b) => b, Err(e) => { eprintln!("BLOB_READ_ERR: {e}"); std::process::exit(1); } };
            let pfx_us = format!("{prefix}_");
            fab.blobs.retain(|k, _| !k.starts_with(&pfx_us));
            let mut shards = 0usize;
            let mut max_shard = 0usize;
            for (idx, chunk) in raw.chunks(12_000).enumerate() {
                max_shard = max_shard.max(chunk.len());
                fab.blobs.insert(format!("{prefix}_{idx:03}"), std::sync::Arc::new(chunk.to_vec()));
                shards += 1;
            }
            if let Err(e) = fab.save_cold(&p) { eprintln!("SAVE_ERR: {e}"); std::process::exit(1); }
            println!("{{\"ok\":true,\"prefix\":\"{prefix}\",\"shards\":{shards},\"total_bytes\":{},\"max_shard_bytes\":{max_shard}}}", raw.len());
        }
        "--self-rebuild" => {
            let mut zero_ort = false;
            let mut both = false;
            let mut opt_opt: Option<String> = None;
            let mut lto_opt: Option<String> = None;
            let mut out_opt: Option<PathBuf> = None;
            let mut out_dir_opt: Option<PathBuf> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--zero-ort" => { zero_ort = true; i += 1; }
                    "--both" => { both = true; i += 1; }
                    "--opt" if i + 1 < args.len() => {
                        let v = args[i + 1].as_str();
                        if v == "z" || v == "s" || v == "3" || v == "2" { opt_opt = Some(v.to_string()); }
                        else { eprintln!("SELF_REBUILD_ERR: bad --opt {v}"); std::process::exit(2); }
                        i += 2;
                    }
                    "--lto" if i + 1 < args.len() => {
                        let v = args[i + 1].as_str();
                        if v == "fat" || v == "thin" || v == "off" { lto_opt = Some(v.to_string()); }
                        else { eprintln!("SELF_REBUILD_ERR: bad --lto {v}"); std::process::exit(2); }
                        i += 2;
                    }
                    "--out" if i + 1 < args.len() => { out_opt = Some(PathBuf::from(&args[i + 1])); i += 2; }
                    "--out-dir" if i + 1 < args.len() => { out_dir_opt = Some(PathBuf::from(&args[i + 1])); i += 2; }
                    _ => { i += 1; }
                }
            }
            let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("."));
            let src_cands = [
                PathBuf::from("src/main.rs"),
                exe_dir.join("../../src/main.rs"),
                PathBuf::from("/opt/k12-pure/src/main.rs"),
            ];
            let Some(src_path) = src_cands.iter().find(|p| p.exists()).cloned() else {
                eprintln!("SELF_REBUILD_ERR: src/main.rs not found");
                std::process::exit(1);
            };
            if both {
                let t0 = std::time::Instant::now();
                let dir = out_dir_opt.unwrap_or_else(|| exe_dir.clone());
                let p_full = dir.join("k12_pure");
                let p_zort = dir.join("k12_pure_zero_ort");
                let z_opt = if cfg!(target_os = "macos") { "z" } else { "s" };
                let (r_full, r_zort) = std::thread::scope(|s| {
                    let sp = &src_path;
                    let pf = &p_full;
                    let pz = &p_zort;
                    let hf = s.spawn(move || run_rustc_rebuild(sp, pf, false, "s", "thin"));
                    let hz = s.spawn(move || run_rustc_rebuild(sp, pz, true, z_opt, "fat"));
                    (
                        hf.join().unwrap_or_else(|_| Err("full_rebuild_panic".into())),
                        hz.join().unwrap_or_else(|_| Err("zort_rebuild_panic".into())),
                    )
                });
                let (f_sz, f_ms) = match r_full { Ok(v) => v, Err(e) => { eprintln!("SELF_REBUILD_ERR full: {e}"); std::process::exit(1); } };
                let (z_sz, z_ms) = match r_zort { Ok(v) => v, Err(e) => { eprintln!("SELF_REBUILD_ERR zero_ort: {e}"); std::process::exit(1); } };
                println!(
                    "{{\"ok\":true,\"both\":true,\"elapsed_ms\":{},\"full\":{{\"path\":\"{}\",\"bytes\":{f_sz},\"lto\":\"thin\",\"opt\":\"s\",\"elapsed_ms\":{f_ms}}},\"zero_ort\":{{\"path\":\"{}\",\"bytes\":{z_sz},\"lto\":\"fat\",\"opt\":\"{z_opt}\",\"elapsed_ms\":{z_ms},\"under_1mb\":{}}}}}",
                    t0.elapsed().as_millis(),
                    p_full.display().to_string().replace('\\', "\\\\").replace('"', "\\\""),
                    p_zort.display().to_string().replace('\\', "\\\\").replace('"', "\\\""),
                    z_sz < 1_048_576
                );
            } else {
                let opt_lvl = opt_opt.unwrap_or_else(|| "s".to_string());
                let lto = lto_opt.unwrap_or_else(|| if zero_ort { "fat".to_string() } else { "thin".to_string() });
                let out_path = out_opt.unwrap_or_else(|| exe_dir.join(if zero_ort { "k12_pure_zero_ort" } else { "k12_pure" }));
                match run_rustc_rebuild(&src_path, &out_path, zero_ort, &opt_lvl, &lto) {
                    Ok((sz, ms)) => println!(
                        "{{\"ok\":true,\"zero_ort\":{zero_ort},\"opt\":\"{opt_lvl}\",\"lto\":\"{lto}\",\"elapsed_ms\":{ms},\"path\":\"{}\",\"bytes\":{sz},\"under_1mb\":{}}}",
                        out_path.display().to_string().replace('\\', "\\\\").replace('"', "\\\""),
                        sz < 1_048_576
                    ),
                    Err(e) => { eprintln!("SELF_REBUILD_ERR: {e}"); std::process::exit(1); }
                }
            }
        }
        "--daemon" => {
            let mut cold = default_cold_path();
            let mut interval_s: u64 = 300;
            let mut once = false;
            let mut persist = true;
            let mut do_rep = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--cold" if i + 1 < args.len() => { cold = PathBuf::from(&args[i + 1]); i += 2; }
                    "--interval" if i + 1 < args.len() => { interval_s = args[i + 1].parse().unwrap_or(300).max(5); i += 2; }
                    "--once" => { once = true; i += 1; }
                    "--dry-run" => { persist = false; i += 1; }
                    "--persist" => { persist = true; i += 1; }
                    "--replicate" => { do_rep = true; i += 1; }
                    _ => { i += 1; }
                }
            }
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            lock_sandbox_or_exit(req_sandbox, false);
            let mut tick_n: u64 = 0;
            loop {
                tick_n += 1;
                let _ = fab.refresh_if_stale();
                let res = fab.call_grid("OPT12", "tick", &[GridVal::Bool(persist)]);
                match res {
                    Ok(v) => {
                        let ok = match &v { GridVal::Map(m) => m.get("ok").map(|x| x.as_bool()).unwrap_or(false), _ => false };
                        let rep_json = if ok && persist && do_rep {
                            replicate_cold_native(&cold, None)
                        } else {
                            "null".to_string()
                        };
                        println!("{{\"daemon\":true,\"tick\":{tick_n},\"ok\":{ok},\"replicated\":{rep_json},\"result\":{}}}", v.to_json());
                        let _ = std::io::stdout().flush();
                        if once { std::process::exit(if ok { 0 } else { 1 }); }
                    }
                    Err(e) => {
                        eprintln!("{{\"daemon\":true,\"tick\":{tick_n},\"ok\":false,\"error\":\"{}\"}}", e.replace('"', "\\\""));
                        if once { std::process::exit(1); }
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(interval_s));
            }
        }
        "--replicate" => {
            let mut cold_opt: Option<PathBuf> = None;
            let mut verified_sha: Option<String> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--verified-sha" if i + 1 < args.len() => { verified_sha = Some(args[i + 1].clone()); i += 2; }
                    s if cold_opt.is_none() => { cold_opt = Some(PathBuf::from(s)); i += 1; }
                    _ => { i += 1; }
                }
            }
            let cold = cold_opt.unwrap_or_else(default_cold_path);
            let j = replicate_cold_native(&cold, verified_sha.as_deref());
            println!("{j}");
            if !j.contains("\"ok\":true") { std::process::exit(1); }
        }
        "--ship" => {
            let t_all = std::time::Instant::now();
            let mut cold = default_cold_path();
            let mut base_opt: Option<PathBuf> = None;
            let mut vps_opt: Option<String> = None;
            let mut force_full = false;
            let mut rebuild_vps = false;
            let mut profile = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--cold" if i + 1 < args.len() => { cold = PathBuf::from(&args[i + 1]); i += 2; }
                    "--base" if i + 1 < args.len() => { base_opt = Some(PathBuf::from(&args[i + 1])); i += 2; }
                    "--vps" if i + 1 < args.len() => { vps_opt = Some(args[i + 1].clone()); i += 2; }
                    "--full" => { force_full = true; i += 1; }
                    "--rebuild-vps" => { rebuild_vps = true; i += 1; }
                    "--profile" => { profile = true; i += 1; }
                    _ => { i += 1; }
                }
            }
            if base_opt.is_none() && !force_full {
                if let Ok(home) = std::env::var("HOME") {
                    let cand = PathBuf::from(home).join("k12/k12_cold.k12f");
                    if cand.exists() && fs::canonicalize(&cand).ok() != fs::canonicalize(&cold).ok() {
                        base_opt = Some(cand);
                    }
                }
            }
            let raw = match fs::read(&cold) { Ok(b) => b, Err(e) => { eprintln!("{{\"ok\":false,\"error\":\"read:{e}\"}}"); std::process::exit(1); } };
            let sha = crate::vm::sha256_bytes_hex(&raw);
            let mut fab = match GridFabric::load_fabric(&raw) { Ok(f) => f, Err(e) => { eprintln!("{{\"ok\":false,\"error\":\"load:{e}\"}}"); std::process::exit(1); } };
            lock_sandbox_or_exit(req_sandbox, false);
            let tv = std::time::Instant::now();
            let (mode, passed, failed, slowest_json, ok_v, failures) = if !force_full && base_opt.as_ref().map(|p| p.exists()).unwrap_or(false) {
                let bp = base_opt.as_ref().unwrap();
                let changed = match compute_dirty_grids(&fab, bp) { Ok(v) => v, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
                if changed.is_empty() {
                    let packed = fab.pack_fabric();
                    if let Err(e) = GridFabric::load_fabric(&packed) { eprintln!("{e}"); std::process::exit(1); }
                    ("dirty", 0usize, 0usize, "[]".to_string(), true, Vec::new())
                } else {
                    let affected = expand_affected_grids(&mut fab, &changed);
                    let rep = fab.verify_grids(&affected);
                    let packed = fab.pack_fabric();
                    if let Err(e) = GridFabric::load_fabric(&packed) { eprintln!("{e}"); std::process::exit(1); }
                    ("dirty", rep.passed, rep.failed, timings_top_json(&rep.timings_ms, 15), rep.ok, rep.failures)
                }
            } else {
                let rep = fab.verify_all();
                let packed = fab.pack_fabric();
                let mut rel = match GridFabric::load_fabric(&packed) { Ok(r) => r, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
                let r2 = rel.verify_all();
                let mut fl = rep.failures;
                fl.extend(r2.failures);
                ("full", rep.passed, rep.failed + r2.failed, timings_top_json(&rep.timings_ms, 15), rep.ok && r2.ok, fl)
            };
            let verify_ms = tv.elapsed().as_millis() as u64;
            if !ok_v {
                eprintln!("{{\"ok\":false,\"stage\":\"verify\",\"mode\":\"{mode}\",\"failed\":{failed},\"failures\":{:?}}}", failures);
                std::process::exit(1);
            }
            let tr = std::time::Instant::now();
            let rep_json = replicate_cold_native(&cold, Some(&sha));
            let replicate_ms = tr.elapsed().as_millis() as u64;
            let mut vps_ms = 0u64;
            let mut vps_json = "null".to_string();
            if let Some(host) = vps_opt {
                let tp = std::time::Instant::now();
                let cold_dst = format!("{host}:/opt/k12-pure/k12_cold.k12f.new");
                let st_c = std::process::Command::new("scp").arg("-q").arg(&cold).arg(&cold_dst).status();
                if !st_c.map(|s| s.success()).unwrap_or(false) {
                    eprintln!("{{\"ok\":false,\"stage\":\"scp_cold\"}}");
                    std::process::exit(1);
                }
                if rebuild_vps {
                    let mut rs_files = Vec::new();
                    if let Ok(rd) = fs::read_dir("src") {
                        for e in rd.flatten() {
                            let ep = e.path();
                            if ep.extension().and_then(|x| x.to_str()) == Some("rs") { rs_files.push(ep); }
                        }
                    }
                    rs_files.sort();
                    if !rs_files.is_empty() {
                        let mut sc = std::process::Command::new("scp");
                        sc.arg("-q");
                        for rf in &rs_files { sc.arg(rf); }
                        sc.arg(format!("{host}:/opt/k12-pure/src/"));
                        if !sc.status().map(|s| s.success()).unwrap_or(false) {
                            eprintln!("{{\"ok\":false,\"stage\":\"scp_src\"}}");
                            std::process::exit(1);
                        }
                    }
                }
                let remote_cmd = if rebuild_vps {
                    "cd /opt/k12-pure && ./k12_pure --self-rebuild --both --out-dir /opt/k12-pure && mv /opt/k12-pure/k12_cold.k12f.new /opt/k12-pure/k12_cold.k12f && systemctl restart k12-pure.service && sleep 1 && systemctl is-active k12-pure.service && sha256sum /opt/k12-pure/k12_cold.k12f | awk '{print $1}'"
                } else {
                    "cd /opt/k12-pure && mv /opt/k12-pure/k12_cold.k12f.new /opt/k12-pure/k12_cold.k12f && systemctl restart k12-pure.service && sleep 1 && systemctl is-active k12-pure.service && sha256sum /opt/k12-pure/k12_cold.k12f | awk '{print $1}'"
                };
                let out = std::process::Command::new("ssh").arg(&host).arg(remote_cmd).output();
                match out {
                    Ok(o) if o.status.success() => {
                        let so = String::from_utf8_lossy(&o.stdout);
                        let lines: Vec<&str> = so.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
                        let active = lines.iter().any(|l| *l == "active");
                        let rsha = lines.last().copied().unwrap_or("");
                        let sha_ok = rsha == sha;
                        vps_ms = tp.elapsed().as_millis() as u64;
                        vps_json = format!("{{\"ok\":{},\"active\":{active},\"sha_match\":{sha_ok},\"remote_sha256\":\"{rsha}\"}}", active && sha_ok);
                        if !(active && sha_ok) {
                            eprintln!("{{\"ok\":false,\"stage\":\"vps_verify\",\"vps\":{vps_json}}}");
                            std::process::exit(1);
                        }
                    }
                    Ok(o) => {
                        eprintln!("{{\"ok\":false,\"stage\":\"vps_cmd\",\"stderr\":\"{}\"}}", String::from_utf8_lossy(&o.stderr).replace('"', "\\\"").replace('\n', " "));
                        std::process::exit(1);
                    }
                    Err(e) => {
                        eprintln!("{{\"ok\":false,\"stage\":\"ssh\",\"error\":\"{e}\"}}");
                        std::process::exit(1);
                    }
                }
            }
            let prof_frag = if profile { format!(",\"slowest_ms\":{slowest_json}") } else { String::new() };
            println!(
                "{{\"ok\":true,\"mode\":\"{mode}\",\"passed\":{passed},\"failed\":{failed},\"sha256\":\"{sha}\",\"verify_ms\":{verify_ms},\"replicate_ms\":{replicate_ms},\"vps_ms\":{vps_ms},\"total_ms\":{}{prof_frag},\"replicated\":{rep_json},\"vps\":{vps_json}}}",
                t_all.elapsed().as_millis()
            );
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
            lock_sandbox_or_exit(req_sandbox, false);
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
            lock_sandbox_or_exit(req_sandbox, false);
            let call_args: Vec<GridVal> = pos_args[2..].iter().map(|s| parse_cli_arg(s)).collect();
            match fab.call_grid(&pos_args[0], &pos_args[1], &call_args) {
                Ok(v) => println!("{}", v.to_json()),
                Err(e) => { eprintln!("CALL_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--run" => {
            let mut cold = default_cold_path();
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            if pos_args.len() < 2 {
                eprintln!("Usage: k12_pure --run <GRID> <FN> [args...] [--cold <file>]");
                std::process::exit(2);
            }
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let extra = &pos_args[2..];
            let call_args: Vec<GridVal> = extra.iter().map(|s| parse_cli_arg(s)).collect();
            let val = match fab.call_grid(&pos_args[0], &pos_args[1], &call_args) {
                Ok(v) => v,
                Err(e) => { eprintln!("RUN_CALL_ERR: {e}"); std::process::exit(1); }
            };
            let cmd_str = val.as_str_owned();
            if cmd_str.trim().is_empty() {
                eprintln!("RUN_EMPTY_CMD");
                std::process::exit(1);
            }
            if let Ok(GridVal::Map(chk)) = fab.call_grid("SG12", "check-cmd", &[GridVal::Str(cmd_str.clone())]) {
                if !chk.get("allowed").map(|v| v.as_bool()).unwrap_or(true) {
                    eprintln!("RUN_BLOCKED_SG12: {}", GridVal::Map(chk).to_json());
                    std::process::exit(1);
                }
            }
            let dir = cold.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from(&args[0]));
            let status = std::process::Command::new("bash")
                .args(["-euo", "pipefail", "-c", &cmd_str, "--"])
                .args(extra)
                .env("K12_PURE_BIN", &exe)
                .env("K12_COLD_FILE", &cold)
                .env("K12_DIR", dir)
                .status();
            match status {
                Ok(st) => std::process::exit(st.code().unwrap_or(1)),
                Err(e) => { eprintln!("RUN_SPAWN_ERR: {e}"); std::process::exit(1); }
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
        "--define-file" => {
            let mut cold = default_cold_path();
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            if pos_args.len() < 3 { eprintln!("Usage: k12_pure --define-file <GRID> <SPHERE> <FILE> [--cold <file>]"); std::process::exit(2); }
            let sp: u8 = pos_args[1].parse().unwrap_or(1);
            let src = match fs::read_to_string(&pos_args[2]) { Ok(s) => s, Err(e) => { eprintln!("DEFINE_FILE_READ_ERR: {e}"); std::process::exit(1); } };
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            match fab.define_grid_atomic(&pos_args[0], sp, &src) {
                Ok(v) => println!("{}", v.to_json()),
                Err(e) => { eprintln!("DEFINE_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--voice-clone" => {
            let mut cold = default_cold_path();
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            let body = match pos_args.first().map(|s| s.as_str()) {
                Some("-") | None => {
                    use std::io::Read;
                    let mut s = String::new();
                    let _ = std::io::stdin().read_to_string(&mut s);
                    s
                }
                Some(raw) => raw.to_string(),
            };
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let (ok, resp) = crate::voice::clone_voice_with_fabric(&body, &mut fab);
            println!("{resp}");
            if !ok { std::process::exit(1); }
        }
        "--voice-stt" => {
            let mut cold = default_cold_path();
            let mut fmt = String::from("json");
            let mut engine = String::from("auto");
            let mut out_path: Option<PathBuf> = None;
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--format" && i + 1 < args.len() { fmt = args[i+1].to_lowercase(); i += 2; continue; }
                if args[i] == "--engine" && i + 1 < args.len() { engine = args[i+1].to_lowercase(); i += 2; continue; }
                if args[i] == "--out" && i + 1 < args.len() { out_path = Some(PathBuf::from(&args[i+1])); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            let Some(fpath) = pos_args.first() else { eprintln!("Usage: k12_pure --voice-stt <path_or_url> [--engine micro|parakeet|auto] [--format json|srt|vtt|md] [--out <file>] [--cold <file>]"); std::process::exit(2); };
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            match crate::voice::transcribe_media_with_engine(fpath, &engine, &mut fab) {
                Ok((res, used_eng)) => {
                    let segs_gv = GridVal::list(res.segments.iter().map(|s| s.to_grid_val()).collect());
                    let rendered = match fmt.as_str() {
                        "srt" => fab.call_grid("VC12", "format-srt", &[segs_gv]).map(|v| v.as_str_owned()),
                        "vtt" => fab.call_grid("VC12", "format-vtt", &[segs_gv]).map(|v| v.as_str_owned()),
                        "md" => {
                            let title = Path::new(fpath).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| fpath.clone());
                            fab.call_grid("VC12", "format-md", &[GridVal::Str(title), segs_gv]).map(|v| v.as_str_owned())
                        }
                        _ => {
                            let mut m = std::collections::BTreeMap::new();
                            m.insert("ok".into(), GridVal::Bool(true));
                            m.insert("engine".into(), GridVal::Str(used_eng.into()));
                            m.insert("zero_ort".into(), GridVal::Bool(used_eng == "k12_micro_asr_v1_zero_ort"));
                            m.insert("transcript".into(), GridVal::Str(res.text));
                            m.insert("raw_transcript".into(), GridVal::Str(res.raw_text));
                            m.insert("segments".into(), segs_gv);
                            m.insert("audio_sec".into(), GridVal::Float(res.audio_sec));
                            m.insert("elapsed_ms".into(), GridVal::Int(res.elapsed_ms));
                            m.insert("rtf_x".into(), GridVal::Float(res.rtf_x));
                            m.insert("chunks".into(), GridVal::Int(res.chunks as i64));
                            Ok(GridVal::map(m).to_json())
                        }
                    };
                    match rendered {
                        Ok(txt) => {
                            if let Some(op) = out_path {
                                if let Err(e) = fs::write(&op, &txt) { eprintln!("VOICE_STT_WRITE_ERR: {e}"); std::process::exit(1); }
                                println!("{{\"ok\":true,\"out\":{},\"bytes\":{},\"engine\":{},\"rtf_x\":{},\"audio_sec\":{}}}", GridVal::Str(op.to_string_lossy().to_string()).to_json(), txt.len(), GridVal::Str(used_eng.into()).to_json(), res.rtf_x, res.audio_sec);
                            } else {
                                println!("{txt}");
                            }
                        }
                        Err(e) => { eprintln!("VOICE_STT_FMT_ERR: {e}"); std::process::exit(1); }
                    }
                }
                Err(e) => { eprintln!("VOICE_STT_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--media-probe" => {
            let Some(fpath) = args.get(2) else {
                eprintln!("Usage: k12_pure --media-probe <file>");
                std::process::exit(2);
            };
            match crate::voice::probe_media_container(Path::new(fpath)) {
                Ok(js) => println!("{js}"),
                Err(e) => { eprintln!("MEDIA_PROBE_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--media-trim" => {
            let (Some(in_p), Some(out_p), Some(st_s), Some(du_s)) = (args.get(2), args.get(3), args.get(4), args.get(5)) else {
                eprintln!("Usage: k12_pure --media-trim <in> <out> <start_s> <dur_s>");
                std::process::exit(2);
            };
            let start_s: f64 = st_s.parse::<f64>().unwrap_or(0.0).max(0.0);
            let dur_s: f64 = du_s.parse::<f64>().unwrap_or(0.0).max(0.0);
            match crate::voice::trim_media_lossless(Path::new(in_p), Path::new(out_p), start_s, dur_s) {
                Ok(js) => println!("{js}"),
                Err(e) => { eprintln!("MEDIA_TRIM_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--gpu-bench" => {
            #[cfg(target_os = "macos")]
            println!("{}", crate::metal::gpu_bench());
            #[cfg(not(target_os = "macos"))]
            println!("{{\"ok\":false,\"error\":\"metal_macos_only\"}}");
        }
        "--voice-tts" => {
            let mut cold = default_cold_path();
            let mut out_path: Option<PathBuf> = None;
            let mut parts = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i + 1]); i += 2; continue; }
                if args[i] == "--out" && i + 1 < args.len() { out_path = Some(PathBuf::from(&args[i + 1])); i += 2; continue; }
                parts.push(args[i].clone()); i += 1;
            }
            if parts.is_empty() { eprintln!("Usage: k12_pure --voice-tts <text> [--out <file.wav>] [--cold <file>]"); std::process::exit(2); }
            let text = parts.join(" ");
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            lock_sandbox_or_exit(req_sandbox, false);
            match crate::voice::synthesize_micro_tts_wav(&text, &mut fab) {
                Ok((wav, audio_sec, elapsed_ms, rtf_x)) => {
                    let out_s = if let Some(ref op) = out_path {
                        if let Err(e) = fs::write(op, &wav) { eprintln!("VOICE_TTS_WRITE_ERR: {e}"); std::process::exit(1); }
                        GridVal::Str(op.to_string_lossy().to_string()).to_json()
                    } else {
                        "null".to_string()
                    };
                    println!("{{\"ok\":true,\"engine\":\"k12_micro_tts_v1_zero_ort\",\"zero_ort\":true,\"audio_sec\":{audio_sec},\"elapsed_ms\":{elapsed_ms},\"rtf_x\":{rtf_x},\"wav_bytes\":{},\"out\":{out_s}}}", wav.len());
                }
                Err(e) => { eprintln!("VOICE_TTS_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--mesh-worker" => {
            let mut cold = default_cold_path();
            let mut interval: u64 = 15;
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--interval" && i + 1 < args.len() { interval = args[i+1].parse().unwrap_or(15); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            let base = pos_args.first().map(|s| s.as_str()).unwrap_or("https://k12.beto.group");
            let peer = pos_args.get(1).map(|s| s.as_str()).unwrap_or("mac-arm64");
            let mode = pos_args.get(2).map(|s| s.as_str()).unwrap_or("once");
            run_mesh_worker(base, peer, mode, interval, &cold);
        }
        "--voice-worker" => {
            let mut cold = default_cold_path();
            let mut idle: u64 = 180;
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--idle" && i + 1 < args.len() { idle = args[i+1].parse().unwrap_or(180); i += 2; continue; }
                i += 1;
            }
            crate::voice::run_voice_worker(&cold, idle);
        }
        "--llm-worker" => {
            let mut model_dir = crate::llm::default_llm_dir();
            let mut idle: u64 = 180;
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--model-dir" && i + 1 < args.len() { model_dir = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--idle" && i + 1 < args.len() { idle = args[i+1].parse().unwrap_or(180); i += 2; continue; }
                i += 1;
            }
            crate::llm::run_llm_worker(&model_dir, idle);
        }
        "--llm-gen" => {
            let mut model_dir = crate::llm::default_llm_dir();
            let mut max_tokens: i64 = 48;
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--model-dir" && i + 1 < args.len() { model_dir = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--max-tokens" && i + 1 < args.len() { max_tokens = args[i+1].parse().unwrap_or(48); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            if pos_args.is_empty() { eprintln!("Usage: k12_pure --llm-gen <prompt> [--max-tokens <n>] [--model-dir <dir>]"); std::process::exit(2); }
            let mut req_m = std::collections::BTreeMap::new();
            req_m.insert("prompt".into(), GridVal::Str(pos_args.join(" ")));
            req_m.insert("max_tokens".into(), GridVal::Int(max_tokens));
            let mut mdl_opt = None;
            let resp = crate::llm::handle_llm_json(&GridVal::map(req_m).to_json(), &mut mdl_opt, &model_dir);
            println!("{resp}");
            if resp.contains("\"ok\":false") { std::process::exit(1); }
        }
        "--merge-runtime" => {
            let (Some(code_p), Some(live_p), Some(out_p)) = (args.get(2), args.get(3), args.get(4)) else {
                eprintln!("Usage: k12_pure --merge-runtime <new_code_cold> <live_runtime_cold> <out_cold>");
                std::process::exit(2);
            };
            let mut code_fab = match GridFabric::open_cold(Path::new(code_p)) { Ok(f) => f, Err(e) => { eprintln!("CODE_OPEN_ERR: {e}"); std::process::exit(1); } };
            let mut live_fab = match GridFabric::open_cold(Path::new(live_p)) { Ok(f) => f, Err(e) => { eprintln!("LIVE_OPEN_ERR: {e}"); std::process::exit(1); } };
            let (pat_n, keys) = merge_runtime_fabrics(&mut code_fab, &mut live_fab);
            if let Err(e) = code_fab.save_cold(Path::new(out_p)) { eprintln!("MERGE_SAVE_ERR: {e}"); std::process::exit(1); }
            let kj: Vec<String> = keys.iter().map(|k| GridVal::Str(k.clone()).to_json()).collect();
            println!("{{\"ok\":true,\"grids\":{},\"preserved_pat_grids\":{},\"preserved_keys\":[{}]}}", code_fab.grids.len(), pat_n, kj.join(","));
        }
        "--research" => {
            let mut cold = default_cold_path();
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            let Some(inp) = pos_args.first() else { eprintln!("Usage: k12_pure --research <url_or_query> [cold]"); std::process::exit(2); };
            if let Some(c) = pos_args.get(1) { cold = PathBuf::from(c); }
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let mut req_m = std::collections::BTreeMap::new();
            req_m.insert("input".into(), GridVal::Str(inp.clone()));
            req_m.insert("stt".into(), GridVal::Bool(true));
            let body_s = GridVal::map(req_m).to_json();
            let t0 = std::time::Instant::now();
            match fab.call_grid("BR12_FIND", "handle-http", &[GridVal::Str(body_s)]) {
                Ok(GridVal::Map(m)) => {
                    if let Some(GridVal::Map(rm)) = m.get("k12_research") {
                        let url = rm.get("url").map(|v| v.as_str_owned()).unwrap_or_default();
                        let q = rm.get("q").map(|v| v.as_str_owned()).unwrap_or_default();
                        let stt_on = rm.get("stt").map(|v| v.as_bool()).unwrap_or(!url.trim().is_empty());
                        let id = rm.get("id").map(|v| v.as_str_owned()).unwrap_or_else(|| "k12_cli".into());
                        let mut ctx_map = std::collections::BTreeMap::new();
                        let mut stt_ms: i64 = 0;
                        if stt_on && !url.trim().is_empty() {
                            let mut sr = std::collections::BTreeMap::new();
                            sr.insert("mode".into(), GridVal::Str("stt".into()));
                            sr.insert("page_url".into(), GridVal::Str(url.clone()));
                            sr.insert("id".into(), GridVal::Str(id));
                            let ts = std::time::Instant::now();
                            let (_, sjson) = crate::voice::clone_voice_with_fabric(&GridVal::map(sr).to_json(), &mut fab);
                            stt_ms = ts.elapsed().as_millis() as i64;
                            if let Ok(GridVal::Map(sm)) = crate::vm::json_parse(&sjson) {
                                for k in ["ok", "transcript", "raw_transcript", "caption", "author", "strategy", "src_mode", "audio_sec", "error", "elapsed_ms"] {
                                    if let Some(v) = sm.get(k) { ctx_map.insert(k.to_string(), v.clone()); }
                                }
                            }
                        }
                        ctx_map.insert("stt_ms".into(), GridVal::Int(stt_ms));
                        let target = if !url.trim().is_empty() { url } else { q };
                        match fab.call_grid("BR12_FIND", "research-with-context", &[GridVal::Str(target), GridVal::map(ctx_map)]) {
                            Ok(GridVal::Map(om)) => {
                                let mut om2 = (*om).clone();
                                om2.insert("elapsed_ms".into(), GridVal::Int(t0.elapsed().as_millis() as i64));
                                om2.insert("stt_ms".into(), GridVal::Int(stt_ms));
                                println!("{}", GridVal::map(om2).to_json());
                            }
                            Ok(v) => println!("{}", v.to_json()),
                            Err(e) => { eprintln!("RESEARCH_ERR: {e}"); std::process::exit(1); }
                        }
                    } else if let Some(b) = m.get("body") {
                        println!("{}", b.as_str_owned());
                    } else {
                        println!("{}", GridVal::Map(m).to_json());
                    }
                }
                Ok(v) => println!("{}", v.to_json()),
                Err(e) => { eprintln!("RESEARCH_ERR: {e}"); std::process::exit(1); }
            }
        }
        "--batch" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let _ = std::thread::available_parallelism();
            lock_sandbox_or_exit(req_sandbox, false);
            let (stdin, stdout) = (std::io::stdin(), std::io::stdout());
            let mut out = stdout.lock();
            for line_res in stdin.lock().lines() {
                let Ok(line) = line_res else { break };
                let s = line.trim();
                if s.is_empty() { continue; }
                let resp = match parse_cli_arg(s) {
                    GridVal::Map(m) => match m.get("op").map(|v| v.as_str_owned()).as_deref() {
                        Some("verify_grids") => {
                            let ids: Vec<String> = match m.get("ids") {
                                Some(GridVal::List(xs)) => xs.iter().map(|x| x.as_str_owned()).collect(),
                                _ => fab.grids.keys().cloned().collect(),
                            };
                            let r = fab.verify_grids(&ids);
                            let fj: Vec<String> = r.failures.iter().map(|x| GridVal::Str(x.clone()).to_json()).collect();
                            format!("{{\"ok\":{},\"grids\":{},\"passed\":{},\"failed\":{},\"failures\":[{}]}}", r.ok, r.grids, r.passed, r.failed, fj.join(","))
                        }
                        Some("call") => {
                            let g = m.get("grid").map(|v| v.as_str_owned()).unwrap_or_default();
                            let f = m.get("fn").map(|v| v.as_str_owned()).unwrap_or_default();
                            let ca = match m.get("args") { Some(GridVal::List(xs)) => xs.to_vec(), _ => vec![] };
                            match fab.call_grid(&g, &f, &ca) { Ok(v) => format!("{{\"ok\":true,\"res\":{}}}", v.to_json()), Err(e) => format!("{{\"ok\":false,\"error\":{}}}", GridVal::Str(e).to_json()) }
                        }
                        Some("grid_src") => fab.grids.get(&m.get("grid").map(|v| v.as_str_owned()).unwrap_or_default()).map(|g| format!("{{\"ok\":true,\"src\":{}}}", GridVal::Str(g.src.clone()).to_json())).unwrap_or_else(|| "{\"ok\":false,\"error\":\"not_found\"}".into()),
                        _ => "{\"ok\":false,\"error\":\"unknown_op\"}".into(),
                    },
                    _ => "{\"ok\":false,\"error\":\"bad_json\"}".into(),
                };
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
            }
        }
        "--mcp" => {
            let unsafe_nl = args.iter().any(|a| a == "--unsafe-no-lease")
                || std::env::var("K12_UNSAFE_NO_LEASE").ok().as_deref() == Some("1");
            let p = args.iter().skip(2).find(|a| !a.starts_with('-')).map(PathBuf::from).unwrap_or_else(default_cold_path);
            #[cfg(unix)]
            let exe_path = std::env::current_exe().ok();
            #[cfg(unix)]
            let boot_exe_sig = exe_path.as_deref().and_then(exe_file_sig);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            if unsafe_nl {
                if let Some(mc) = fab.grids.get_mut("MC12") {
                    mc.data.insert("require_lease".into(), GridVal::Bool(false));
                }
                eprintln!("[k12] WARNING: --unsafe-no-lease active (capability leases disabled in memory)");
            }
            lock_sandbox_or_exit(req_sandbox, false);
            let stdin = std::io::stdin();
            let stdout = std::sync::Arc::new(std::sync::Mutex::new(std::io::stdout()));
            let initialized = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            #[cfg(unix)]
            let last_sig = std::sync::Arc::new(std::sync::Mutex::new(exe_file_sig(&p)));
            #[cfg(unix)]
            let emit_if_sig_changed = |path: &std::path::Path,
                                       last: &std::sync::Arc<std::sync::Mutex<Option<(u64, u128, u64)>>>,
                                       init: &std::sync::Arc<std::sync::atomic::AtomicBool>,
                                       out: &std::sync::Arc<std::sync::Mutex<std::io::Stdout>>| {
                if !init.load(std::sync::atomic::Ordering::Relaxed) { return; }
                let Some(cur) = exe_file_sig(path) else { return; };
                if cur.2 == 0 { return; }
                let changed = {
                    let Ok(mut guard) = last.lock() else { return; };
                    if *guard != Some(cur) { *guard = Some(cur); true } else { false }
                };
                if changed {
                    if let Ok(mut w) = out.lock() {
                        let _ = w.write_all(MCP_LIST_CHANGED_NOTE.as_bytes());
                        let _ = w.flush();
                    }
                }
            };
            #[cfg(unix)]
            if !crate::sandbox::is_ephemeral() {
                let w_path = p.clone();
                let w_last = std::sync::Arc::clone(&last_sig);
                let w_init = std::sync::Arc::clone(&initialized);
                let w_out = std::sync::Arc::clone(&stdout);
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    emit_if_sig_changed(&w_path, &w_last, &w_init, &w_out);
                });
            }
            let dispatch_line = |fab: &mut GridFabric, out: &std::sync::Arc<std::sync::Mutex<std::io::Stdout>>, line: String| {
                if line.contains("\"initialize\"") {
                    initialized.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                if let Err(e) = fab.refresh_if_stale() { eprintln!("RELOAD_ERR: {e}"); }
                if unsafe_nl {
                    if let Some(mc) = fab.grids.get_mut("MC12") {
                        mc.data.insert("require_lease".into(), GridVal::Bool(false));
                    }
                }
                if let Ok(v) = fab.call_grid("MC12", "handle-rpc", &[GridVal::Str(line)]) {
                    let s = v.as_str_owned();
                    if !s.is_empty() && s != "null" {
                        if let Ok(mut w) = out.lock() {
                            let _ = w.write_all(s.as_bytes());
                            let _ = w.write_all(b"\n");
                            let _ = w.flush();
                        }
                    }
                }
                #[cfg(unix)]
                emit_if_sig_changed(&p, &last_sig, &initialized, out);
            };
            if let Ok(pending) = std::env::var("K12_MCP_PENDING_LINE") {
                std::env::remove_var("K12_MCP_PENDING_LINE");
                if !pending.trim().is_empty() {
                    dispatch_line(&mut fab, &stdout, pending);
                }
            }
            for line_res in stdin.lock().lines() {
                let Ok(line) = line_res else { break };
                if line.trim().is_empty() { continue; }
                #[cfg(unix)]
                if let Some(ref ep) = exe_path {
                    maybe_self_exec_mcp(ep, boot_exe_sig, &line);
                }
                dispatch_line(&mut fab, &stdout, line);
            }
        }
        "--serve" => {
            let unsafe_nl = args.iter().any(|a| a == "--unsafe-no-lease")
                || std::env::var("K12_UNSAFE_NO_LEASE").ok().as_deref() == Some("1");
            let pos: Vec<&str> = args.iter().skip(2).filter(|a| !a.starts_with('-')).map(|s| s.as_str()).collect();
            let port: u16 = pos.first().and_then(|s| s.parse().ok()).unwrap_or(8092);
            let p = pos.get(1).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            if unsafe_nl {
                if let Some(mc) = fab.grids.get_mut("MC12") {
                    mc.data.insert("require_lease".into(), GridVal::Bool(false));
                }
                eprintln!("[k12] WARNING: --unsafe-no-lease active (capability leases disabled in memory)");
            }
            let listener = match TcpListener::bind(("127.0.0.1", port)) { Ok(l) => l, Err(e) => { eprintln!("BIND_ERR: {e}"); std::process::exit(1); } };
            lock_sandbox_or_exit(req_sandbox, true);
            serve_loop(listener, fab, "plain_local");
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
        "--render-audio" => {
            let mut cold = default_cold_path();
            let mut voice_wav: Option<Vec<u8>> = None;
            let mut pos = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--voice-wav" && i + 1 < args.len() { voice_wav = fs::read(&args[i+1]).ok(); i += 2; continue; }
                pos.push(args[i].clone()); i += 1;
            }
            if pos.len() < 2 {
                eprintln!("Usage: k12_pure --render-audio <req.json> <out.wav> [--voice-wav <wav>] [--cold <file>]");
                std::process::exit(2);
            }
            let raw = match fs::read_to_string(&pos[0]) { Ok(s) => s, Err(e) => { eprintln!("READ_ERR: {e}"); std::process::exit(1); } };
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            match crate::host::build_studio_audio_and_align_with_voice(&mut fab, &raw, voice_wav.as_deref()) {
                Ok((_, wav, has_vo)) => {
                    if let Err(e) = fs::write(&pos[1], &wav) { eprintln!("WRITE_ERR: {e}"); std::process::exit(1); }
                    println!("{{\"ok\":true,\"bytes\":{},\"has_voice\":{has_vo}}}", wav.len());
                }
                Err((st, body)) => { eprintln!("AUDIO_ERR ({st}): {body}"); std::process::exit(1); }
            }
        }
        "--render-video" => {
            let mut cold = default_cold_path();
            let mut draft = false;
            let mut voice_wav: Option<Vec<u8>> = None;
            let mut pos = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                if args[i] == "--voice-wav" && i + 1 < args.len() { voice_wav = fs::read(&args[i+1]).ok(); i += 2; continue; }
                if args[i] == "--draft" { draft = true; i += 1; continue; }
                pos.push(args[i].clone()); i += 1;
            }
            if pos.len() < 2 {
                eprintln!("Usage: k12_pure --render-video <timeline.json> <out.mp4> [--draft] [--voice-wav <wav>] [--cold <file>]");
                std::process::exit(2);
            }
            let raw = match fs::read_to_string(&pos[0]) { Ok(s) => s, Err(e) => { eprintln!("READ_ERR: {e}"); std::process::exit(1); } };
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            match crate::host::render_timeline_to_mp4_with_voice(&mut fab, &raw, draft, voice_wav.as_deref()) {
                Ok(bytes) => {
                    if let Err(e) = fs::write(&pos[1], &bytes) { eprintln!("WRITE_ERR: {e}"); std::process::exit(1); }
                    println!("{{\"ok\":true,\"bytes\":{},\"out\":\"{}\"}}", bytes.len(), pos[1]);
                }
                Err((st, body)) => { eprintln!("RENDER_ERR ({st}): {body}"); std::process::exit(1); }
            }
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
            eprintln!("Usage: k12_pure [--sandbox] [--ephemeral] [--try [cold] | --hw-probe | --sandbox-self-test | --promote-guide | --seed <dir> <cold> | --merge-runtime <code_cold> <live_cold> <out_cold> | --pack-public <in> <out> | --emit-files <G> <F> <dir> | --source <G> [cold] | --run <G> <F> [args...] | --verify-all [cold] | --chat <p> | --call <G> <F> [args...] | --define <G> <SP> <SRC> | --define-file <G> <SP> <FILE> | --research <url_or_query> [cold] | --llm-worker [--model-dir <d>] [--idle <s>] | --llm-gen <p> [--max-tokens <n>] [--model-dir <d>] | --mesh-worker <url> <peer> [once|loop] [--interval <s>] | --voice-clone <JSON|-> | --voice-stt <wav> | --mcp [--unsafe-no-lease] [cold] | --serve [--unsafe-no-lease] <port> [cold] | --serve-http-stdio [cold] | --serve-tls-plugin <cmd> <port> <cert> <key> [cold] | --serve-tls <port> <cert> <key> [cold]]");
            std::process::exit(2);
        }
    }
}
#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{BufReader, Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::host::{
        handle_http_io, host_http_fetch_opts, parse_curl_http_output, percent_decode,
        query_grid_fetch_policy,
    };
    use crate::vm::{json_parse, GridFabric, GridVal, OpId};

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
        assert_eq!(u16::from_le_bytes([packed[4], packed[5]]), 6);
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

        fab.apply_op(OpId::GridMapPut, vec![GridVal::Str("WI1".into()), GridVal::Str("m".into()), GridVal::Str("a".into()), GridVal::Int(7)], 0).unwrap();
        assert_eq!(fab.apply_op(OpId::GridMapGet, vec![GridVal::Str("WI1".into()), GridVal::Str("m".into()), GridVal::Str("a".into())], 0).unwrap().as_i64(), 7);
        assert!(matches!(fab.apply_op(OpId::GridMapGet, vec![GridVal::Str("WI1".into()), GridVal::Str("m".into()), GridVal::Str("miss".into())], 0).unwrap(), GridVal::Null));
        fab.apply_op(OpId::GridMapPut2, vec![GridVal::Str("WI1".into()), GridVal::Str("p".into()), GridVal::Str("w1".into()), GridVal::Str("d1".into()), GridVal::Int(3)], 0).unwrap();
        let inner = fab.apply_op(OpId::GridMapGet, vec![GridVal::Str("WI1".into()), GridVal::Str("p".into()), GridVal::Str("w1".into())], 0).unwrap();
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

        reader.define_grid_atomic("SELF1", 1, "(grid \"SELF1\" (sphere 1) (fn v () 2) (test \"ok\" (== (v) 2)))").unwrap();
        assert!(!reader.refresh_if_stale().unwrap(), "self-save should not trigger reload");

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
        let miss = fab.apply_op(OpId::GridDelete, vec![GridVal::Str("NOPE".into())], 0).unwrap();
        assert_eq!(miss.to_json(), "{\"error\":\"grid not found: NOPE\",\"ok\":false}");
        let ok = fab.apply_op(OpId::GridDelete, vec![GridVal::Str("DEL1".into())], 0).unwrap();
        assert_eq!(ok.to_json(), "{\"deleted\":\"DEL1\",\"ok\":true}");
        assert!(fab.grids.get("DEL1").is_none());
        let rel = GridFabric::open_cold(&path).unwrap();
        assert!(rel.grids.get("DEL1").is_none(), "deleted grid must not persist in K12F v2");
        let _ = fs::remove_file(&path);
    }

    #[cfg(unix)]
    #[test]
    fn mcp_list_changed_notification_json_valid() {
        let parsed = crate::vm::json_parse(crate::MCP_LIST_CHANGED_NOTE.trim()).expect("valid JSON");
        let GridVal::Map(m) = parsed else { panic!("expected map"); };
        assert_eq!(m.get("jsonrpc").unwrap().as_str_owned(), "2.0");
        assert_eq!(m.get("method").unwrap().as_str_owned(), "notifications/tools/list_changed");
    }

    #[test]
    fn stt_chunk_windows_and_wav_header() {
        let one = crate::voice::build_chunk_windows(20 * 16_000);
        assert_eq!(one, vec![(0, 20 * 16_000, 0, 0)]);
        let multi = crate::voice::build_chunk_windows(65 * 16_000);
        assert_eq!(multi.len(), 3);
        assert_eq!(multi[0].2, 0); assert_eq!(multi[0].3, 12);
        assert_eq!(multi[1].2, 12); assert_eq!(multi[1].3, 12);
        assert_eq!(multi[2].2, 12); assert_eq!(multi[2].3, 0);
        let mut hdr = vec![0u8; 44];
        hdr[0..4].copy_from_slice(b"RIFF");
        hdr[8..12].copy_from_slice(b"WAVE");
        hdr[22..24].copy_from_slice(&1u16.to_le_bytes());
        hdr[24..28].copy_from_slice(&16_000u32.to_le_bytes());
        assert!(crate::voice::wav_is_16k_mono(&hdr));
        hdr[24..28].copy_from_slice(&44_100u32.to_le_bytes());
        assert!(!crate::voice::wav_is_16k_mono(&hdr));
        // Silence-aware cut: loud speech with a quiet gap at 26s cuts cleanly at ~26s with zero overlap
        let mut pcm = vec![0.25f32; 40 * 16_000];
        for s in (26 * 16_000)..(26 * 16_000 + 3200) { pcm[s] = 0.0; }
        let sw = crate::voice::build_silence_chunk_windows(&pcm);
        assert_eq!(sw.len(), 2);
        assert_eq!(sw[0].2, 0); assert_eq!(sw[0].3, 0);
        assert_eq!(sw[1].2, 0); assert_eq!(sw[1].3, 0);
        assert!(sw[0].1 >= 26 * 16_000 && sw[0].1 <= 26 * 16_000 + 3200);
    }

    #[test]
    fn k12_micro_asr_binary_and_forward_ok() {
        // Synthetic tiny K12M v1 model (d=32, n_blocks=1, vocab=29)
        let d = 32u16; let nb = 1u16; let v = 29u16;
        let mut buf = Vec::new();
        buf.extend_from_slice(b"K12M");
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&d.to_le_bytes());
        buf.extend_from_slice(&nb.to_le_bytes());
        buf.extend_from_slice(&v.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        let push_f16 = |b: &mut Vec<u8>, n: usize| {
            b.push(0); b.extend_from_slice(&(n as u32).to_le_bytes());
            b.extend(std::iter::repeat(0u8).take(n * 2));
        };
        let push_q4 = |b: &mut Vec<u8>, n: usize| {
            b.push(1); b.extend_from_slice(&(n as u32).to_le_bytes());
            b.extend(std::iter::repeat(0x88u8).take((n / 32) * 18));
        };
        let du = d as usize;
        push_q4(&mut buf, du * 80 * 5); push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, du);
        push_q4(&mut buf, du * du * 5); push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, du);
        push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, du * 15); push_f16(&mut buf, du);
        push_q4(&mut buf, du * 2 * du); push_f16(&mut buf, du * 2); push_q4(&mut buf, du * du); push_f16(&mut buf, du);
        push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, (v as usize) * du); push_f16(&mut buf, v as usize);
        let m = crate::voice::K12MicroAsr::from_bytes(&buf).expect("parse K12M");
        let mel = vec![0.0f32; 80 * 40];
        let ids = m.forward_greedy(&mel, 40);
        assert_eq!(ids.len(), 10);

        let mut fab = GridFabric::default();
        for (idx, chunk) in buf.chunks(12_000).enumerate() {
            fab.blobs.insert(format!("vc12_micro_asr_{idx:03}"), std::sync::Arc::new(chunk.to_vec()));
        }
        let mf = crate::voice::K12MicroAsr::load_from_fabric(&fab).expect("load folded K12M");
        let ids_f = mf.forward_greedy(&mel, 40);
        assert_eq!(ids_f, ids, "folded blob loader must match raw K12M");
    }

    #[test]
    fn k12_micro_asr_blob_fold_roundtrip_ok() {
        let mut fab = GridFabric::default();
        assert!(crate::voice::K12MicroAsr::load_from_fabric(&fab).is_err());
        let d = 32u16; let nb = 1u16; let v = 29u16;
        let mut buf = Vec::new();
        buf.extend_from_slice(b"K12M");
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&d.to_le_bytes());
        buf.extend_from_slice(&nb.to_le_bytes());
        buf.extend_from_slice(&v.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        let push_f16 = |b: &mut Vec<u8>, n: usize| {
            b.push(0); b.extend_from_slice(&(n as u32).to_le_bytes());
            b.extend(std::iter::repeat(0u8).take(n * 2));
        };
        let push_q4 = |b: &mut Vec<u8>, n: usize| {
            b.push(1); b.extend_from_slice(&(n as u32).to_le_bytes());
            b.extend(std::iter::repeat(0x88u8).take((n / 32) * 18));
        };
        let du = d as usize;
        push_q4(&mut buf, du * 80 * 5); push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, du);
        push_q4(&mut buf, du * du * 5); push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, du);
        push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, du * 15); push_f16(&mut buf, du);
        push_q4(&mut buf, du * 2 * du); push_f16(&mut buf, du * 2); push_q4(&mut buf, du * du); push_f16(&mut buf, du);
        push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, (v as usize) * du); push_f16(&mut buf, v as usize);
        for (idx, chunk) in buf.chunks(12_000).enumerate() {
            assert!(chunk.len() <= 12_000);
            fab.blobs.insert(format!("vc12_micro_asr_{idx:03}"), std::sync::Arc::new(chunk.to_vec()));
        }
        let m_raw = crate::voice::K12MicroAsr::from_bytes(&buf).expect("raw K12M");
        let m_fold = crate::voice::K12MicroAsr::load_from_fabric(&fab).expect("folded K12M");
        let mel = vec![0.0f32; 80 * 40];
        assert_eq!(m_fold.forward_greedy(&mel, 40), m_raw.forward_greedy(&mel, 40));
    }

    #[test]
    fn k12_graph_runner_matches_micro_asr_bit_exact() {
        let d = 32u16; let nb = 1u16; let v = 29u16;
        let mut buf = Vec::new();
        buf.extend_from_slice(b"K12M");
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&d.to_le_bytes());
        buf.extend_from_slice(&nb.to_le_bytes());
        buf.extend_from_slice(&v.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        let mut seed = 17u32;
        let mut next_u16 = || -> u16 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let bits = (seed >> 20) & 0x0f;
            if bits == 0 { 0x3800 } else { 0x3000 + (bits as u16) * 0x0080 }
        };
        let push_f16 = |b: &mut Vec<u8>, n: usize, f: &mut dyn FnMut() -> u16| {
            b.push(0); b.extend_from_slice(&(n as u32).to_le_bytes());
            for _ in 0..n { b.extend_from_slice(&f().to_le_bytes()); }
        };
        let push_q4 = |b: &mut Vec<u8>, n: usize| {
            b.push(1); b.extend_from_slice(&(n as u32).to_le_bytes());
            for g in 0..(n / 32) {
                b.extend_from_slice(&0x2800u16.to_le_bytes());
                for j in 0..16 { b.push((((g + j) % 15) as u8) | ((((g * 3 + j) % 15) as u8) << 4)); }
            }
        };
        let du = d as usize;
        push_q4(&mut buf, du * 80 * 5); push_f16(&mut buf, du, &mut next_u16); push_f16(&mut buf, du, &mut next_u16); push_f16(&mut buf, du, &mut next_u16);
        push_q4(&mut buf, du * du * 5); push_f16(&mut buf, du, &mut next_u16); push_f16(&mut buf, du, &mut next_u16); push_f16(&mut buf, du, &mut next_u16);
        push_f16(&mut buf, du, &mut next_u16); push_f16(&mut buf, du, &mut next_u16); push_f16(&mut buf, du * 15, &mut next_u16); push_f16(&mut buf, du, &mut next_u16);
        push_q4(&mut buf, du * 2 * du); push_f16(&mut buf, du * 2, &mut next_u16); push_q4(&mut buf, du * du); push_f16(&mut buf, du, &mut next_u16);
        push_f16(&mut buf, du, &mut next_u16); push_f16(&mut buf, du, &mut next_u16); push_f16(&mut buf, (v as usize) * du, &mut next_u16); push_f16(&mut buf, v as usize, &mut next_u16);

        let m = crate::voice::K12MicroAsr::from_bytes(&buf).expect("parse K12M");
        let spec_json = r#"[
          {"op":"conv1d_silu_ln","c_in":80,"c_out":32,"k":5,"stride":2,"pad":2,"w":0,"b":1,"ln_w":2,"ln_b":3},
          {"op":"conv1d_silu_ln","c_in":32,"c_out":32,"k":5,"stride":2,"pad":2,"w":4,"b":5,"ln_w":6,"ln_b":7},
          {"op":"res_ln_dwconv_swiglu","d":32,"k":15,"dil":1,"ln_w":8,"ln_b":9,"dw_w":10,"dw_b":11,"w_up":12,"b_up":13,"w_dn":14,"b_dn":15},
          {"op":"ln_linear_argmax","d":32,"vocab":29,"ln_w":16,"ln_b":17,"w":18,"b":19}
        ]"#;
        let gv = crate::vm::json_parse(spec_json).expect("spec json");
        let ops = crate::voice::parse_k12_graph_ops(&gv).expect("parse ops");
        let mel: Vec<f32> = (0..(80 * 44)).map(|i| ((i % 13) as f32 - 6.0) * 0.1).collect();
        let ref_ids = m.forward_greedy(&mel, 44);
        let graph_ids = crate::voice::K12MicroAsr::run_graph_greedy(&m.tensors, &ops, &mel, 44).expect("run graph");
        assert_eq!(graph_ids, ref_ids, "declarative graph runner must match K12MicroAsr bit-exact");

        // Verify generic LinearAct graph (future Micro-TTS / MLP with 0 new Rust!)
        let lin_tensors = vec![
            vec![1.0f32, 0.0, 0.0, 1.0], vec![0.0f32, 0.0],
            vec![2.0f32, -1.0], vec![0.5f32],
        ];
        let lin_gv = crate::vm::json_parse(r#"[
          {"op":"linear_act","in_d":2,"out_d":2,"act":"silu","w":0,"b":1},
          {"op":"linear_act","in_d":2,"out_d":1,"act":"none","w":2,"b":3}
        ]"#).unwrap();
        let lin_ops = crate::voice::parse_k12_graph_ops(&lin_gv).unwrap();
        let y = crate::voice::run_k12_linear_graph(&lin_tensors, &lin_ops, &[2.0, 0.0], 1).unwrap();
        let expect = 2.0 * (2.0 / (1.0 + (-2.0f32).exp())) + 0.5;
        assert!((y[0] - expect).abs() < 1e-5, "linear graph mismatch: {} vs {expect}", y[0]);
    }

    #[test]
    fn ctc_beam_lexicon_resolves_ambiguous_word_ok() {
        // Vocab: 0=blank, 1=' ', 2='a', 3='b', 4='c', ..., 12='k', ..., 21='t'
        let v = 29usize;
        let mut logits = vec![-10.0f32; 4 * v];
        // Frame 0: 'k' (12) = 2.2 slightly above 'c' (4) = 2.0
        logits[12] = 2.2; logits[4] = 2.0;
        // Frame 1: 'a' (2) = 5.0
        logits[v + 2] = 5.0;
        // Frame 2: 't' (21) = 5.0
        logits[2 * v + 21] = 5.0;
        // Frame 3: ' ' (1) = 5.0
        logits[3 * v + 1] = 5.0;
        let empty = std::collections::HashSet::new();
        let greedy = crate::voice::ctc_prefix_beam_decode(&logits, 4, v, 1, &empty, 0.0);
        assert_eq!(greedy, "kat", "beam=1 without lexicon should pick kat");
        let mut lex = std::collections::HashSet::new();
        lex.insert("cat".to_string());
        let beamed = crate::voice::ctc_prefix_beam_decode(&logits, 4, v, 8, &lex, 1.5);
        assert_eq!(beamed, "cat", "beam=8 with lexicon should resolve cat");
    }

    #[test]
    fn neon_dot_f32_and_griffin_lim_ok() {
        let a: Vec<f32> = (0..163).map(|i| ((i % 17) as f32 - 8.0) * 0.125).collect();
        let b: Vec<f32> = (0..163).map(|i| ((i % 13) as f32 - 6.0) * 0.2).collect();
        let ref_dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
        let fast_dot = crate::voice::dot_f32(&a, &b);
        assert!((fast_dot - ref_dot).abs() < 1e-4, "dot_f32 mismatch: {fast_dot} vs {ref_dot}");

        let frames = 12usize;
        let mel = vec![-2.0f32; 80 * frames];
        let pcm = crate::voice::synth_mel80_griffin_lim(&mel, frames, 2);
        assert_eq!(pcm.len(), frames * 160);
        assert!(pcm.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn k12_micro_tts_binary_graph_and_wav_ok() {
        let (in_d, d, nb, nm) = (36u16, 32u16, 1u16, 80u16);
        let mut buf = Vec::new();
        buf.extend_from_slice(b"K12T");
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&in_d.to_le_bytes());
        buf.extend_from_slice(&d.to_le_bytes());
        buf.extend_from_slice(&nb.to_le_bytes());
        buf.extend_from_slice(&nm.to_le_bytes());
        let push_f16 = |b: &mut Vec<u8>, n: usize| {
            b.push(0); b.extend_from_slice(&(n as u32).to_le_bytes());
            b.extend(std::iter::repeat(0u8).take(n * 2));
        };
        let push_q4 = |b: &mut Vec<u8>, n: usize| {
            b.push(1); b.extend_from_slice(&(n as u32).to_le_bytes());
            b.extend(std::iter::repeat(0x88u8).take((n / 32) * 18));
        };
        let du = d as usize;
        push_f16(&mut buf, du * in_d as usize); push_f16(&mut buf, du);
        push_f16(&mut buf, du); push_f16(&mut buf, du); push_f16(&mut buf, du * 9); push_f16(&mut buf, du);
        push_q4(&mut buf, du * 2 * du); push_f16(&mut buf, du * 2); push_q4(&mut buf, du * du); push_f16(&mut buf, du);
        push_f16(&mut buf, nm as usize * du); push_f16(&mut buf, nm as usize);

        let mut fab = GridFabric::default();
        for (idx, chunk) in buf.chunks(12_000).enumerate() {
            fab.blobs.insert(format!("vc12_micro_tts_{idx:03}"), std::sync::Arc::new(chunk.to_vec()));
        }
        let tts = crate::voice::K12MicroTts::load_from_fabric(&fab).expect("load folded K12T");
        let spec = crate::vm::json_parse(r#"[
          {"op":"linear_act","in_d":36,"out_d":32,"act":"silu","w":0,"b":1},
          {"op":"res_ln_dwconv_swiglu","d":32,"k":9,"dil":1,"ln_w":2,"ln_b":3,"dw_w":4,"dw_b":5,"w_up":6,"b_up":7,"w_dn":8,"b_dn":9},
          {"op":"linear_act","in_d":32,"out_d":80,"act":"none","w":10,"b":11}
        ]"#).unwrap();
        let ops = crate::voice::parse_k12_graph_ops(&spec).unwrap();
        let pcm = tts.synthesize_with_ops("hi k", &ops, 2).expect("synth");
        assert!(pcm.len() >= 160 * 10);
        let wav = crate::voice::encode_wav_pcm16(&pcm, 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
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

    #[test]
    fn pack_fabric_public_strips_secrets_and_reloads() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let tmp_cold = std::env::temp_dir().join(format!("k12_pub_test_{}_{}.k12f", std::process::id(), stamp));
        fs::copy("k12_cold.k12f", &tmp_cold).expect("copy cold");
        let mut fab = GridFabric::open_cold(&tmp_cold).expect("open tmp cold");
        fab.call_grid("MC12", "set-lease-mode", &[GridVal::Bool(true), GridVal::Str("deadbeef0123456789abcdefsecret99".into())]).expect("set lease");
        let _ = fs::remove_file(&tmp_cold);
        let pub_bytes = fab.pack_fabric_public();
        let pub_low = String::from_utf8_lossy(&pub_bytes).to_ascii_lowercase();
        assert!(!pub_low.contains("deadbeef0123456789abcdefsecret99"), "secret leaked in pack_fabric_public (case-insensitive)");
        assert_eq!(fab.grids.get("MC12").unwrap().data.get("require_lease").map(|v| v.as_bool()), Some(true), "original fabric mutated");
        let rel = GridFabric::load_fabric(&pub_bytes).expect("reload public fabric");
        assert_eq!(rel.grids.get("MC12").unwrap().data.get("require_lease").map(|v| v.as_bool()), Some(true), "public require_lease must be true (fail-closed)");
        assert!(rel.grids.get("MC12").unwrap().data.get("lease_secret").is_none(), "public lease_secret must be absent");

        let mut wb = GridFabric::default();
        wb.define_grid_atomic("MC12", 8, r#"(grid "MC12" (sphere 8) (data "require_lease" false) (fn set-sec (s) (do (grid-set-data "MC12" "require_lease" true) (grid-set-data "MC12" "lease_secret" s))))"#).unwrap();
        wb.call_grid("MC12", "set-sec", &[GridVal::Str("deadbeef0123456789abcdefsecret99".into())]).unwrap();
        wb.define_grid_atomic("WB12", 11, r#"(grid "WB12" (sphere 11) (fn handle-http (req) (map-of "pack_public" (map-of "content_type" "application/octet-stream" "cache_control" "no-cache"))))"#).unwrap();
        let req = b"GET /k12-cold.k12f HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let mut reader = BufReader::new(&req[..]);
        let mut out = Vec::new();
        assert!(handle_http_io(&mut reader, &mut out, &mut wb, "plain_local"));
        let out_low = String::from_utf8_lossy(&out).to_ascii_lowercase();
        assert!(!out_low.contains("deadbeef0123456789abcdefsecret99"), "secret leaked over HTTP pack_public");
        assert!(String::from_utf8_lossy(&out).starts_with("HTTP/1.1 200 OK\r\n"));
    }

    #[test]
    fn local_file_blocks_traversal_and_dotfiles() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("k12_lf_{}_{}", std::process::id(), stamp));
        fs::create_dir_all(&dir).unwrap();
        let good_file = dir.join("sample.bin");
        fs::write(&good_file, b"\x00asm\x01\x00\x00\x00").unwrap();
        let cold_file = dir.join("test.k12f");
        let mut fab = GridFabric::default();
        fab.cold_path = Some(cold_file);
        let wb_src = r#"(grid "WB12" (sphere 11)
          (fn handle-http (req)
            (let ((p (get req "path")))
              (map-of "local_file" (map-of "file" (slice p 1 (len p)) "content_type" "application/wasm" "cache_control" "no-cache")))))"#;
        fab.define_grid_atomic("WB12", 11, wb_src).unwrap();

        for bad in ["/../etc/passwd", "/.lease_secret", "/a..b", "/my_secret.bin"] {
            let req = format!("GET {bad} HTTP/1.1\r\nHost: localhost\r\n\r\n");
            let mut reader = BufReader::new(req.as_bytes());
            let mut out = Vec::new();
            assert!(handle_http_io(&mut reader, &mut out, &mut fab, "plain_local"));
            let resp = String::from_utf8_lossy(&out);
            assert!(resp.contains("403 Forbidden"), "bad={bad} resp={resp}");
        }
        let ok_req = b"GET /sample.bin HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let mut reader = BufReader::new(&ok_req[..]);
        let mut out = Vec::new();
        assert!(handle_http_io(&mut reader, &mut out, &mut fab, "plain_local"));
        assert!(out.starts_with(b"HTTP/1.1 200 OK\r\n"));
        assert!(out.ends_with(b"\x00asm\x01\x00\x00\x00"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_file_supports_studio_out_range_206_and_head() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("k12_lf206_{}_{}", std::process::id(), stamp));
        let so_dir = dir.join("studio_out");
        fs::create_dir_all(&so_dir).unwrap();
        fs::write(so_dir.join("clip.mp4"), b"0123456789AB").unwrap();
        let cold_file = dir.join("test.k12f");
        let mut fab = GridFabric::default();
        fab.cold_path = Some(cold_file);
        let wb_src = r#"(grid "WB12" (sphere 11)
          (fn handle-http (req)
            (let ((p (get req "path")))
              (cond
                ((starts-with p "/badsub/") (map-of "local_file" (map-of "subdir" "../etc" "file" "passwd" "content_type" "text/plain" "cache_control" "no-cache")))
                ((starts-with p "/backup/") (map-of "local_file" (map-of "subdir" "backups" "file" "clip.mp4" "content_type" "video/mp4" "cache_control" "no-cache")))
                (true (map-of "local_file" (map-of "subdir" "studio_out" "file" "clip.mp4" "content_type" "video/mp4" "cache_control" "no-cache")))))))"#;
        fab.define_grid_atomic("WB12", 11, wb_src).unwrap();

        for bad in ["/badsub/passwd", "/backup/clip.mp4"] {
            let req = format!("GET {bad} HTTP/1.1\r\nHost: localhost\r\n\r\n");
            let mut reader = BufReader::new(req.as_bytes());
            let mut out = Vec::new();
            assert!(handle_http_io(&mut reader, &mut out, &mut fab, "plain_local"));
            assert!(String::from_utf8_lossy(&out).contains("403 Forbidden"), "bad={bad}");
        }

        let r0 = b"GET /clip.mp4 HTTP/1.1\r\nHost: localhost\r\nRange: bytes=0-3\r\n\r\n";
        let mut out = Vec::new();
        assert!(handle_http_io(&mut BufReader::new(&r0[..]), &mut out, &mut fab, "plain_local"));
        let s0 = String::from_utf8_lossy(&out);
        assert!(s0.starts_with("HTTP/1.1 206 Partial Content\r\n"), "{s0}");
        assert!(s0.contains("Content-Range: bytes 0-3/12\r\n"), "{s0}");
        assert!(s0.contains("Accept-Ranges: bytes\r\n"), "{s0}");
        assert!(s0.contains("Content-Length: 4\r\n"), "{s0}");
        assert!(out.ends_with(b"\r\n\r\n0123"), "{s0}");

        let r1 = b"GET /clip.mp4 HTTP/1.1\r\nHost: localhost\r\nRange: bytes=8-\r\n\r\n";
        let mut out = Vec::new();
        assert!(handle_http_io(&mut BufReader::new(&r1[..]), &mut out, &mut fab, "plain_local"));
        let s1 = String::from_utf8_lossy(&out);
        assert!(s1.contains("Content-Range: bytes 8-11/12\r\n"), "{s1}");
        assert!(out.ends_with(b"\r\n\r\n89AB"), "{s1}");

        let rbad = b"GET /clip.mp4 HTTP/1.1\r\nHost: localhost\r\nRange: bytes=99-120\r\n\r\n";
        let mut out = Vec::new();
        assert!(handle_http_io(&mut BufReader::new(&rbad[..]), &mut out, &mut fab, "plain_local"));
        assert!(String::from_utf8_lossy(&out).starts_with("HTTP/1.1 416 Range Not Satisfiable\r\n"));

        let hd = b"HEAD /clip.mp4 HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let mut out = Vec::new();
        assert!(handle_http_io(&mut BufReader::new(&hd[..]), &mut out, &mut fab, "plain_local"));
        let sh = String::from_utf8_lossy(&out);
        assert!(sh.starts_with("HTTP/1.1 200 OK\r\n"), "{sh}");
        assert!(sh.contains("Content-Length: 12\r\n"), "{sh}");
        assert!(sh.ends_with("\r\n\r\n"), "HEAD must have empty body: {sh}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn voice_profile_save_list_range_and_delete() {
        fn b64_enc(data: &[u8]) -> String {
            const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
            for ch in data.chunks(3) {
                let b0 = ch[0] as u32;
                let b1 = if ch.len() > 1 { ch[1] as u32 } else { 0 };
                let b2 = if ch.len() > 2 { ch[2] as u32 } else { 0 };
                let n = (b0 << 16) | (b1 << 8) | b2;
                out.push(TBL[((n >> 18) & 63) as usize] as char);
                out.push(TBL[((n >> 12) & 63) as usize] as char);
                out.push(if ch.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
                out.push(if ch.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
            }
            out
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("k12_vp_{}_{}", std::process::id(), stamp));
        fs::create_dir_all(&dir).unwrap();
        let mut fab = GridFabric::default();
        fab.cold_path = Some(dir.join("test.k12f"));
        let wb_src = r#"(grid "WB12" (sphere 11)
          (fn handle-http (req)
            (let ((p (get req "path")))
              (cond
                ((== p "/save") (let ((b (json-parse (get req "body")))) (map-of "voice_profile" (map-of "action" "save" "id" (get b "id") "label" "Beto Test" "notes" "hi" "wav_b64" (get b "wav_b64")))))
                ((== p "/list") (map-of "voice_profile" (map-of "action" "list")))
                ((== p "/del") (let ((b (json-parse (get req "body")))) (map-of "voice_profile" (map-of "action" "delete" "id" (get b "id")))))
                ((starts-with p "/media/") (map-of "local_file" (map-of "subdir" "voice_profiles" "file" (slice p 7 (len p)) "content_type" "audio/wav" "cache_control" "no-store")))
                (true (map-of "status" 404 "headers" (map-of "Content-Type" "text/plain") "body" "nf"))))))"#;
        fab.define_grid_atomic("WB12", 11, wb_src).unwrap();

        let mut pcm = Vec::with_capacity(24_000);
        for i in 0..24_000 {
            pcm.push(0.4 * (2.0 * std::f32::consts::PI * 150.0 * (i as f32) / 16_000.0).sin());
        }
        let wav = crate::voice::encode_wav_pcm16(&pcm, 16_000);
        let b64 = b64_enc(&wav);

        // Save valid WAV
        let body = format!("{{\"id\":\"beto_test\",\"wav_b64\":\"{b64}\"}}");
        let req = format!("POST /save HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        let mut out = Vec::new();
        assert!(handle_http_io(&mut BufReader::new(req.as_bytes()), &mut out, &mut fab, "plain_local"));
        let s = String::from_utf8_lossy(&out);
        assert!(s.starts_with("HTTP/1.1 200 OK\r\n") && s.contains("\"beto_test\"") && s.contains("\"sha256\":"), "{s}");
        assert!(dir.join("voice_profiles/beto_test.wav").exists());

        // List
        let req = b"GET /list HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let mut out = Vec::new();
        assert!(handle_http_io(&mut BufReader::new(&req[..]), &mut out, &mut fab, "plain_local"));
        assert!(String::from_utf8_lossy(&out).contains("\"beto_test\""));

        // Stream Range 206
        let req = b"GET /media/beto_test.wav HTTP/1.1\r\nHost: localhost\r\nRange: bytes=0-15\r\n\r\n";
        let mut out = Vec::new();
        assert!(handle_http_io(&mut BufReader::new(&req[..]), &mut out, &mut fab, "plain_local"));
        let sr = String::from_utf8_lossy(&out);
        assert!(sr.starts_with("HTTP/1.1 206 Partial Content\r\n") && sr.contains("RIFF"), "{sr}");

        // Invalid id & invalid wav
        for bad_b in ["{\"id\":\"../evil\",\"wav_b64\":\"AAAA\"}", "{\"id\":\"bad_wav\",\"wav_b64\":\"AAAA\"}"] {
            let req = format!("POST /save HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{bad_b}", bad_b.len());
            let mut out = Vec::new();
            assert!(handle_http_io(&mut BufReader::new(req.as_bytes()), &mut out, &mut fab, "plain_local"));
            assert!(String::from_utf8_lossy(&out).starts_with("HTTP/1.1 400 Bad Request\r\n"), "bad={bad_b}");
        }

        // Delete
        let dbody = "{\"id\":\"beto_test\"}";
        let req = format!("POST /del HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{dbody}", dbody.len());
        let mut out = Vec::new();
        assert!(handle_http_io(&mut BufReader::new(req.as_bytes()), &mut out, &mut fab, "plain_local"));
        let sd = String::from_utf8_lossy(&out);
        assert!(sd.starts_with("HTTP/1.1 200 OK\r\n") && sd.contains("\"profiles\":[]"), "{sd}");
        assert!(!dir.join("voice_profiles/beto_test.wav").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn page_proxy_strips_csp_injects_base_and_blocks_ssrf() {
        let html = "<html><head><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'\"><title>T</title></head><body><a href=\"/x\">go</a></body></html>";
        let out = crate::host::inject_page_head(html, "<base href=\"https://example.com/\"><script>window.k12Nav=1</script>");
        assert!(!out.to_ascii_lowercase().contains("content-security-policy"), "{out}");
        assert!(out.contains("<base href=\"https://example.com/\">"), "{out}");
        assert!(out.contains("window.k12Nav=1"), "{out}");
        assert!(out.contains("<title>T</title>"), "{out}");

        let mut fab = GridFabric::default();
        let wb_src = r#"(grid "WB12" (sphere 11) (fn handle-http (req) (map-of "page_proxy" (map-of "url" "http://169.254.169.254/latest" "ipv4" false "ua" "K12" "ad_on" false "css" "" "sh" "" "nav" ""))))"#;
        fab.define_grid_atomic("WB12", 11, wb_src).unwrap();
        let req = b"GET /api/proxy/page?u=http://169.254.169.254/latest HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let mut reader = BufReader::new(&req[..]);
        let mut resp = Vec::new();
        assert!(handle_http_io(&mut reader, &mut resp, &mut fab, "plain_local"));
        let s = String::from_utf8_lossy(&resp);
        assert!(s.contains("403 Forbidden") && s.contains("blocked_page_host"), "{s}");
    }

    #[test]
    fn define_file_and_voice_helpers_work() {
        let mut pcm = Vec::with_capacity(3200);
        for i in 0..3200 {
            pcm.push(0.4 * (2.0 * std::f32::consts::PI * 150.0 * (i as f32) / 16_000.0).sin());
        }
        let dna = crate::voice::extract_speaker_dna(&pcm, 16_000);
        assert!(dna.f0_hz >= 140.0 && dna.f0_hz <= 160.0, "f0={}", dna.f0_hz);
        assert!(dna.rms > 0.2);

        let wav = crate::voice::encode_wav_pcm16(&pcm[..160], 16_000);
        assert_eq!(wav.len(), 44 + 320);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");

        let mut re = [0.0f32; 512];
        let mut im = [0.0f32; 512];
        for k in 0..512 { re[k] = (2.0 * std::f32::consts::PI * 8.0 * (k as f32) / 512.0).cos(); }
        crate::voice::fft512(&mut re, &mut im);
        let mag8 = (re[8] * re[8] + im[8] * im[8]).sqrt();
        let mag9 = (re[9] * re[9] + im[9] * im[9]).sqrt();
        assert!(mag8 > 250.0 && mag9 < 1.0, "mag8={mag8} mag9={mag9}");

        let (mel, frames, feat_len) = crate::voice::compute_nemo80_mel(&pcm);
        assert_eq!(mel.len(), 80 * frames);
        assert!(feat_len >= 1 && feat_len <= frames);
        assert!(mel.iter().all(|x| x.is_finite()));
        if frames > feat_len {
            assert_eq!(mel[feat_len], 0.0, "masked tail must be zero");
        }

        #[cfg(not(k12_zero_ort))]
        {
            let mut hdr = b"\x93NUMPY\x01\x00".to_vec();
            let meta = b"{'descr': '<f4', 'fortran_order': False, 'shape': (2,), }          \n";
            hdr.extend_from_slice(&(meta.len() as u16).to_le_bytes());
            hdr.extend_from_slice(meta);
            hdr.extend_from_slice(&1.5f32.to_le_bytes());
            hdr.extend_from_slice(&(-2.25f32).to_le_bytes());
            let parsed = crate::voice::parse_npy_f32(&hdr).unwrap();
            assert_eq!(parsed, vec![1.5f32, -2.25f32]);

            let mut vec256 = b"\x93NUMPY\x01\x00".to_vec();
            let meta256 = b"{'descr': '<f4', 'fortran_order': False, 'shape': (1, 1, 256), } \n";
            vec256.extend_from_slice(&(meta256.len() as u16).to_le_bytes());
            vec256.extend_from_slice(meta256);
            for k in 0..256 { vec256.extend_from_slice(&(k as f32).to_le_bytes()); }
            let fname = b"test_voice.npy";
            let mut zip = Vec::new();
            zip.extend_from_slice(b"PK\x03\x04");
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&[0u8; 8]);
            zip.extend_from_slice(&(vec256.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(vec256.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(fname.len() as u16).to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(fname);
            zip.extend_from_slice(&vec256);
            let cd_off = zip.len() as u32;
            zip.extend_from_slice(b"PK\x01\x02");
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&[0u8; 8]);
            zip.extend_from_slice(&(vec256.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(vec256.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(fname.len() as u16).to_le_bytes());
            zip.extend_from_slice(&[0u8; 12]);
            zip.extend_from_slice(&0u32.to_le_bytes());
            zip.extend_from_slice(fname);
            let cd_sz = (zip.len() as u32) - cd_off;
            zip.extend_from_slice(b"PK\x05\x06");
            zip.extend_from_slice(&[0u8; 4]);
            zip.extend_from_slice(&1u16.to_le_bytes());
            zip.extend_from_slice(&1u16.to_le_bytes());
            zip.extend_from_slice(&cd_sz.to_le_bytes());
            zip.extend_from_slice(&cd_off.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            let vs = crate::voice::load_voices_from_zip(&zip, &["test_voice".into()]).unwrap();
            assert_eq!(vs.get("test_voice").unwrap().len(), 256);
            assert!(crate::voice::load_voices_from_zip(&zip, &["missing".into()]).is_err());
        }

        let mut fab = GridFabric::default();
        let p = std::env::temp_dir().join(format!("k12_df_{}.k12g", std::process::id()));
        fs::write(&p, r#"(grid "DF12" (sphere 1) (fn ping () 42) (test "df" (== (ping) 42)))"#).unwrap();
        let src = fs::read_to_string(&p).unwrap();
        let _ = fs::remove_file(&p);
        fab.define_grid_atomic("DF12", 1, &src).unwrap();
        assert_eq!(fab.call_grid("DF12", "ping", &[]).unwrap().as_i64(), 42);
    }

    #[test]
    fn url_encode_and_http_fetch_many_ssrf_guard() {
        let mut fab = GridFabric::default();
        let src = r#"(grid "RF12_T" (sphere 7)
          (fn enc (s) (url-encode s))
          (fn many (us) (http-fetch-many us 3))
          (test "t_enc" (== (url-encode "CIFAR-100 & code/test 81.15%") "CIFAR-100%20%26%20code%2Ftest%2081.15%25")))"#;
        fab.define_grid_atomic("RF12_T", 7, src).unwrap();
        assert_eq!(
            fab.call_grid("RF12_T", "enc", &[GridVal::Str("hello world+a".into())]).unwrap().as_str_owned(),
            "hello%20world%2Ba"
        );
        let blocked = fab.call_grid(
            "RF12_T",
            "many",
            &[GridVal::list(vec![
                GridVal::Str("http://127.0.0.1:8093/".into()),
                GridVal::Str("file:///etc/passwd".into()),
            ])],
        ).unwrap();
        match blocked {
            GridVal::List(xs) => {
                assert_eq!(xs.len(), 2);
                assert!(!xs[0].to_json().contains("\"ok\":true"));
                assert!(xs[0].to_json().contains("ssrf") || xs[0].to_json().contains("blocked"));
                assert!(!xs[1].to_json().contains("\"ok\":true"));
            }
            _ => panic!("expected list"),
        }
    }

    #[test]
    fn heuristic_linalg_ops_exact() {
        let mut fab = GridFabric::default();
        let src = r#"(grid "LA12_T" (sphere 9)
          (fn run-mm (a b) (mat-mul a b))
          (fn run-solve (a b) (mat-solve a b))
          (fn run-inv (a) (mat-solve a null))
          (fn run-sqrt (c s) (mat-ns-sqrt c s))
          (test "t_la" (let ((a (list (list 4.0 1.0 0.5) (list 1.0 3.0 0.2) (list 0.5 0.2 2.0)))
                             (inv (mat-solve a null))
                             (id (mat-mul a inv))
                             (sq (mat-ns-sqrt a 8))
                             (rec (mat-mul sq sq)))
                         (and (< (abs (- (get (get id 0) 0) 1.0)) 0.000000001)
                              (< (abs (get (get id 0) 1)) 0.000000001)
                              (< (abs (- (get (get id 2) 2) 1.0)) 0.000000001)
                              (< (abs (- (get (get rec 0) 0) 4.0)) 0.001)
                              (< (abs (- (get (get rec 1) 1) 3.0)) 0.001)
                              (< (abs (- (get (get rec 0) 2) 0.5)) 0.001)))))"#;
        fab.define_grid_atomic("LA12_T", 9, src).unwrap();
        let x = GridVal::list(vec![
            GridVal::list(vec![GridVal::Float(1.0), GridVal::Float(1.0)]),
            GridVal::list(vec![GridVal::Float(1.0), GridVal::Float(2.0)]),
            GridVal::list(vec![GridVal::Float(1.0), GridVal::Float(3.0)]),
        ]);
        let y = GridVal::list(vec![GridVal::Float(3.0), GridVal::Float(5.0), GridVal::Float(7.0)]);
        let xt = GridVal::list(vec![
            GridVal::list(vec![GridVal::Float(1.0), GridVal::Float(1.0), GridVal::Float(1.0)]),
            GridVal::list(vec![GridVal::Float(1.0), GridVal::Float(2.0), GridVal::Float(3.0)]),
        ]);
        let xtx = fab.call_grid("LA12_T", "run-mm", &[xt.clone(), x]).unwrap();
        let xty = match (xt, y) {
            (GridVal::List(rs), GridVal::List(ys)) => {
                GridVal::list(rs.iter().map(|rv| match rv {
                    GridVal::List(cs) => GridVal::Float(cs.iter().zip(ys.iter()).map(|(a, b)| a.as_f64() * b.as_f64()).sum()),
                    _ => GridVal::Float(0.0),
                }).collect())
            }
            _ => unreachable!(),
        };
        let mut xtx_r = match xtx { GridVal::List(rs) => (*rs).clone(), _ => unreachable!() };
        for i in 0..2 {
            let mut row = match &xtx_r[i] { GridVal::List(cs) => (**cs).clone(), _ => unreachable!() };
            row[i] = GridVal::Float(row[i].as_f64() + 0.1);
            xtx_r[i] = GridVal::list(row);
        }
        let w = fab.call_grid("LA12_T", "run-solve", &[GridVal::list(xtx_r), xty]).unwrap();
        match w {
            GridVal::List(ws) => {
                assert_eq!(ws.len(), 2);
                assert!((ws[0].as_f64() - 1.0).abs() < 0.2);
                assert!((ws[1].as_f64() - 2.0).abs() < 0.2);
            }
            _ => panic!("expected 1d solution"),
        }
    }

    #[test]
    fn mesh_worker_exec_slice_fp12_and_seal() {
        let mut fab = GridFabric::default();
        fab.define_grid_atomic(
            "FP12", 4,
            r#"(grid "FP12" (sphere 4) (fn draw-batch (s c n sd) (map-of "items" (map (range 0 c) (lam (i) (+ s i))))) (test "ok" true))"#,
        ).unwrap();
        fab.define_grid_atomic(
            "XS12", 4,
            r#"(grid "XS12" (sphere 4) (fn entry-digest (k v) (sha256 (concat "XS12|" (str k) "|" (json-str v)))) (test "ok" true))"#,
        ).unwrap();
        let mut sm = std::collections::BTreeMap::new();
        sm.insert("u_start".into(), GridVal::Int(10));
        sm.insert("slice".into(), GridVal::Int(2));
        let mut jm = std::collections::BTreeMap::new();
        jm.insert("domain".into(), GridVal::Int(1000));
        jm.insert("seed".into(), GridVal::Int(42));
        let (idx, pay, dig) = crate::mesh_exec_slice(&mut fab, "j1", "mac-arm64", "fp12_tr12_verify", &sm, &jm);
        assert_eq!(idx, 2);
        assert_eq!(dig.len(), 64);
        let pj = pay.to_json();
        assert!(pj.contains("\"samples\":8") && pj.contains("\"sum\":108"));
    }

    #[test]
    fn f16_to_f32_and_q4_lora_exact() {
        assert!((crate::llm::f16_to_f32(0x0000) - 0.0).abs() < 1e-6);
        assert!((crate::llm::f16_to_f32(0x3c00) - 1.0).abs() < 1e-6);
        assert!((crate::llm::f16_to_f32(0xb800) + 0.5).abs() < 1e-6);
        // 1 output row, 4 input cols: q_i8 = [2, -1, 0, 3] => nibbles [10, 7, 8, 11]
        let q4 = vec![(10u8) | (7u8 << 4), (8u8) | (11u8 << 4)];
        let sc = vec![0.5f32];
        let x = vec![2.0f32, 4.0, 1.0, -2.0];
        let bias = vec![1.25f32];
        // base = 0.5 * (2*2 + (-1)*4 + 0*1 + 3*(-2)) + 1.25 = 0.5 * (-6) + 1.25 = -1.75
        // lora rank-8: A[0,0]=1.0, B[0,0]=0.5 => lora_delta = 2.0 * (0.5 * (1.0 * 2.0)) = 2.0
        let mut lora_a = vec![0.0f32; 8 * 4];
        lora_a[0] = crate::llm::f16_to_f32(0x3c00);
        let mut lora_b = vec![0.0f32; 1 * 8];
        lora_b[0] = crate::llm::f16_to_f32(0x3800);
        let mut y = vec![0.0f32; 1];
        ref_q4_lora_matvec(&q4, &sc, Some(&bias), &lora_a, &lora_b, &x, &mut y, 4);
        assert!((y[0] - 0.25).abs() < 1e-5, "got {}", y[0]);
    }

    fn ref_q4_lora_matvec(q4: &[u8], sc: &[f32], bias: Option<&[f32]>, lora_a: &[f32], lora_b: &[f32], x: &[f32], out: &mut [f32], in_dim: usize) {
        let rb_n = in_dim / 2;
        let mut ax = [0.0f32; 8];
        for k in 0..8 {
            ax[k] = (0..in_dim).map(|j| lora_a[k * in_dim + j] * x[j]).sum::<f32>() * 2.0;
        }
        for r in 0..out.len() {
            let mut acc = 0.0f32;
            for (ci, &byte) in q4[r * rb_n..(r + 1) * rb_n].iter().enumerate() {
                acc += ((byte & 0x0f) as i32 - 8) as f32 * x[ci * 2] + ((byte >> 4) as i32 - 8) as f32 * x[ci * 2 + 1];
            }
            let mut y = acc * sc[r] + bias.map(|b| b[r]).unwrap_or(0.0);
            for k in 0..8 { y += lora_b[r * 8 + k] * ax[k]; }
            out[r] = y;
        }
    }

    #[test]
    fn q4_i8_fast_matches_f32_and_pool_works() {
        let in_dim = 256usize;
        let out_dim = 640usize;
        let row_bytes = in_dim / 2;
        let mut q4 = vec![0u8; out_dim * row_bytes];
        let mut sc = vec![0.0f32; out_dim];
        let mut bias = vec![0.0f32; out_dim];
        let mut x = vec![0.0f32; in_dim];
        let mut seed: u32 = 0x12345678;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed
        };
        for b in q4.iter_mut() {
            let v0 = (next() % 16) as u8;
            let v1 = (next() % 16) as u8;
            *b = v0 | (v1 << 4);
        }
        for i in 0..out_dim {
            sc[i] = 0.01 + ((next() % 100) as f32) * 0.0005;
            bias[i] = (((next() % 200) as f32) - 100.0) * 0.01;
        }
        for i in 0..in_dim {
            x[i] = (((next() % 2000) as f32) - 1000.0) * 0.001;
        }
        let lora_a = vec![0.01f32; 8 * in_dim];
        let lora_b = vec![-0.02f32; out_dim * 8];
        let mut y_ref = vec![0.0f32; out_dim];
        let mut y_fast = vec![0.0f32; out_dim];
        ref_q4_lora_matvec(&q4, &sc, Some(&bias), &lora_a, &lora_b, &x, &mut y_ref, in_dim);
        let mut qx = crate::llm::QuantX::new(in_dim);
        qx.pack_q4(&x);
        let pool = crate::llm::WorkPool::new(4);
        crate::llm::q4_lora_matvec_fast(&q4, &sc, Some(&bias), &lora_a, &lora_b, &x, &qx, &mut y_fast, in_dim, Some(&pool), false);
        let mut max_abs_err = 0.0f32;
        let mut max_ref = 0.0f32;
        for i in 0..out_dim {
            let e = (y_ref[i] - y_fast[i]).abs();
            if e > max_abs_err { max_abs_err = e; }
            if y_ref[i].abs() > max_ref { max_ref = y_ref[i].abs(); }
        }
        assert!(max_abs_err / max_ref.max(1.0) < 0.015, "err={} ref={}", max_abs_err, max_ref);
    }

    #[test]
    fn prefill_batch_matches_sequential() {
        let batch = 5usize;
        let in_dim = 128usize;
        let out_dim = 512usize;
        let row_bytes = in_dim / 2;
        let mut q4 = vec![0u8; out_dim * row_bytes];
        let mut sc = vec![0.0f32; out_dim];
        let mut bias = vec![0.0f32; out_dim];
        let mut xs = vec![0.0f32; batch * in_dim];
        let mut seed: u32 = 0xCAFEBABE;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed
        };
        for b in q4.iter_mut() {
            *b = ((next() % 16) as u8) | (((next() % 16) as u8) << 4);
        }
        for i in 0..out_dim {
            sc[i] = 0.005 + ((next() % 100) as f32) * 0.0004;
            bias[i] = (((next() % 200) as f32) - 100.0) * 0.01;
        }
        for v in xs.iter_mut() {
            *v = (((next() % 2000) as f32) - 1000.0) * 0.001;
        }
        let lora_a = vec![0.008f32; 8 * in_dim];
        let lora_b = vec![-0.015f32; out_dim * 8];
        let mut qxs: Vec<crate::llm::QuantX> = (0..batch).map(|_| crate::llm::QuantX::new(in_dim)).collect();
        for b in 0..batch {
            qxs[b].pack_q4(&xs[b * in_dim..(b + 1) * in_dim]);
        }
        let pool = crate::llm::WorkPool::new(4);
        let mut y_seq = vec![0.0f32; batch * out_dim];
        for b in 0..batch {
            crate::llm::q4_lora_matvec_fast(
                &q4, &sc, Some(&bias), &lora_a, &lora_b,
                &xs[b * in_dim..(b + 1) * in_dim], &qxs[b],
                &mut y_seq[b * out_dim..(b + 1) * out_dim],
                in_dim, Some(&pool), false,
            );
        }
        let mut y_bat = vec![0.0f32; batch * out_dim];
        crate::llm::q4_lora_matmul_batch(
            &q4, &sc, Some(&bias), &lora_a, &lora_b,
            &xs, &qxs, &mut y_bat, batch, in_dim, out_dim, Some(&pool), false,
        );
        let mut max_diff = 0.0f32;
        for i in 0..(batch * out_dim) {
            let d = (y_seq[i] - y_bat[i]).abs();
            if d > max_diff { max_diff = d; }
        }
        let tol = if cfg!(target_os = "macos") { 0.02 } else { 1e-5 };
        assert!(max_diff < tol, "max_diff={max_diff} tol={tol}");
    }

    #[test]
    fn merge_runtime_preserves_state() {
        let mut code = GridFabric::default();
        let mut live = GridFabric::default();
        code.define_grid_atomic("SL12", 8, r#"(grid "SL12" (sphere 8) (data "night_journal" "[]") (data "episodic_bank" "[]") (fn ver () 2) (test "ok" true))"#).unwrap();
        live.define_grid_atomic("SL12", 8, r#"(grid "SL12" (sphere 8) (data "night_journal" "[{\"seq\":9}]") (data "episodic_bank" "[{\"id\":\"e1\"}]") (fn ver () 1) (test "ok" true))"#).unwrap();
        code.define_grid_atomic("TR12_REGIME", 12, r#"(grid "TR12_REGIME" (sphere 12) (data "paper_ledger" "[]") (test "ok" true))"#).unwrap();
        live.define_grid_atomic("TR12_REGIME", 12, r#"(grid "TR12_REGIME" (sphere 12) (data "paper_ledger" "[{\"p\":1}]") (test "ok" true))"#).unwrap();
        code.define_grid_atomic("LB12", 10, r#"(grid "LB12" (sphere 10) (data "curriculum_tier" 1) (data "tier_history" "[]") (data "last_receipt" null) (test "ok" true))"#).unwrap();
        live.define_grid_atomic("LB12", 10, r#"(grid "LB12" (sphere 10) (data "curriculum_tier" 5) (data "tier_history" "[{\"t\":5}]") (data "last_receipt" null) (test "ok" true))"#).unwrap();
        code.define_grid_atomic("MC12", 8, r#"(grid "MC12" (sphere 8) (data "require_lease" false) (data "lease_secret" "") (test "ok" true))"#).unwrap();
        live.define_grid_atomic("MC12", 8, r#"(grid "MC12" (sphere 8) (data "require_lease" true) (data "lease_secret" "topsec123") (test "ok" true))"#).unwrap();
        live.define_grid_atomic("PAT_TEST1", 8, r#"(grid "PAT_TEST1" (sphere 8) (fn p () 42) (test "ok" true))"#).unwrap();
        let (pat_n, keys) = crate::merge_runtime_fabrics(&mut code, &mut live);
        assert_eq!(pat_n, 1);
        assert!(code.grids.contains_key("PAT_TEST1"));
        assert!(keys.iter().any(|k| k == "SL12.night_journal"));
        assert!(keys.iter().any(|k| k == "TR12_REGIME.paper_ledger"));
        assert!(keys.iter().any(|k| k == "LB12.curriculum_tier"));
        assert!(keys.iter().any(|k| k == "MC12.require_lease"));
        let mut c2 = GridFabric::default();
        let mut l2 = GridFabric::default();
        c2.define_grid_atomic("CH12", 9, r#"(grid "CH12" (sphere 9) (data "evo_weights" (list 100.0)) (data "evo_gen" 0) (data "evo_steps" 0) (data "evo_loss" 0.25) (test "ok" true))"#).unwrap();
        l2.define_grid_atomic("CH12", 9, r#"(grid "CH12" (sphere 9) (data "evo_weights" (list 113.0)) (data "evo_gen" 84) (data "evo_steps" 2688) (data "evo_loss" 0.0004) (test "ok" true))"#).unwrap();
        c2.define_grid_atomic("PROXY12", 11, r#"(grid "PROXY12" (sphere 11) (data "misses" (map-of)) (data "learned_rules" (list)) (test "ok" true))"#).unwrap();
        l2.define_grid_atomic("PROXY12", 11, r#"(grid "PROXY12" (sphere 11) (data "misses" (map-of "foo bar" 3)) (data "learned_rules" (list (map-of "prefix" "foo bar"))) (test "ok" true))"#).unwrap();
        let (_, k2) = crate::merge_runtime_fabrics(&mut c2, &mut l2);
        assert!(k2.iter().any(|k| k == "CH12.evo(84)"));
        assert!(k2.iter().any(|k| k == "PROXY12.misses"));
        assert!(k2.iter().any(|k| k == "PROXY12.learned_rules"));
        assert_eq!(c2.grids.get("CH12").unwrap().data.get("evo_gen").unwrap().as_i64(), 84);
        assert!(keys.iter().any(|k| k == "MC12.lease_secret"));
        assert_eq!(code.grids.get("MC12").unwrap().data.get("require_lease").unwrap().as_bool(), true);
        assert_eq!(code.grids.get("MC12").unwrap().data.get("lease_secret").unwrap().as_str_owned(), "topsec123");
        assert_eq!(code.call_grid("SL12", "ver", &[]).unwrap().as_i64(), 2);
        assert_eq!(code.grids.get("SL12").unwrap().data.get("night_journal").unwrap().as_str_owned(), "[{\"seq\":9}]");
        assert_eq!(code.grids.get("LB12").unwrap().data.get("curriculum_tier").unwrap().as_i64(), 5);
    }

    #[test]
    fn studio_render_validates_and_rejects_bad_timeline() {
        let cold = PathBuf::from("k12_cold.k12f");
        if !cold.exists() { return; }
        let mut fab = GridFabric::open_cold(&cold).unwrap();
        let bad = crate::host::prepare_studio_frames(&mut fab, "{\"size\":[1080,1920],\"clips\":[]}", true);
        assert!(matches!(bad, Err((400, _))));
        let bad_json = crate::host::prepare_studio_frames(&mut fab, "{bad", true);
        assert!(matches!(bad_json, Err((400, _))));
        let ok = crate::host::prepare_studio_frames(
            &mut fab,
            "{\"size\":[1080,1920],\"fps\":2,\"clips\":[{\"id\":\"c1\",\"in\":0,\"out\":1}],\"layers\":[{\"id\":\"l1\",\"type\":\"text\",\"text\":\"K12\",\"start\":0,\"end\":1}]}",
            true,
        ).unwrap();
        assert_eq!(ok.0, 2);
        assert_eq!(ok.1, 540);
        assert_eq!(ok.2, 960);
        assert_eq!(ok.3.len(), 2);
        assert!(ok.3[0].starts_with("<svg "));
    }

    #[test]
    fn studio_abc_synth_and_align_wav() {
        let cold = PathBuf::from("k12_cold.k12f");
        if !cold.exists() { return; }
        let mut fab = GridFabric::open_cold(&cold).unwrap();
        let req = "{\"timeline\":{\"size\":[1080,1920],\"fps\":30,\"clips\":[{\"id\":\"c1\",\"in\":0,\"out\":3}],\"layers\":[{\"id\":\"l1\",\"type\":\"text\",\"text\":\"K12\",\"start\":0,\"end\":3}]},\"audio\":{\"script\":\"\",\"music\":\"launch-hype\",\"bpm\":122,\"use_voice\":false}}";
        let (tl, wav, has_vo) = crate::host::build_studio_audio_and_align(&mut fab, req).unwrap();
        assert!(!has_vo);
        assert_eq!(&wav[0..4], b"RIFF");
        assert!(wav.len() > 60_000, "wav too small: {}", wav.len());
        let chk = fab.call_grid("SCAR12", "check-timeline", &[tl]).unwrap();
        let ok = match chk { GridVal::Map(m) => m.get("ok").map(|v| v.as_bool()).unwrap_or(false), _ => false };
        assert!(ok);
    }

    #[test]
    fn persona_voice_cadence_and_override_ok() {
        assert_eq!(crate::voice::pause_samples_16k(240), 3840);
        assert_eq!(crate::voice::pause_samples_16k(5000), 32000);
        let sents = crate::voice::split_sentences_for_cadence("Watch quietly. No bloat, no theater. Just geometry.");
        assert_eq!(sents.len(), 3);
        assert_eq!(sents[0], "Watch quietly.");
        assert_eq!(sents[2], "Just geometry.");
        let raw = "{\"blend\":[{\"voice\":\"af_nicole\",\"weight\":0.54},{\"voice\":\"bf_lily\",\"weight\":0.28},{\"voice\":\"am_onyx\",\"weight\":0.18}],\"speed\":0.91,\"pause_ms\":240,\"voice_label\":\"persona12:test\"}";
        let val = crate::vm::json_parse(raw).unwrap();
        let ov = crate::voice::parse_persona_override(&val).unwrap();
        assert_eq!(ov.blend.len(), 3);
        assert!((ov.speed - 0.91).abs() < 0.001);
        assert_eq!(ov.pause_ms, 240);
        assert_eq!(ov.voice_label, "persona12:test");
    }

    #[test]
    fn pure_rust_rasterizer_renders_circles_lines_and_text_ok() {
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\" viewBox=\"0 0 64 64\"><rect width=\"64\" height=\"64\" fill=\"#000000\"/><circle cx=\"32\" cy=\"32\" r=\"16\" fill=\"none\" stroke=\"#F5D1F0\" stroke-width=\"2\"/><line x1=\"8\" y1=\"8\" x2=\"56\" y2=\"56\" stroke=\"#38bdf8\" stroke-width=\"2\"/><text x=\"32\" y=\"58\" font-size=\"10\" fill=\"#ffffff\" text-anchor=\"middle\">K12</text></svg>";
        let rgba = crate::raster::render_svg_to_rgba(svg, 64, 64).unwrap();
        assert_eq!(rgba.len(), 64 * 64 * 4);
        let non_black = rgba.chunks_exact(4).filter(|px| px[0] > 20 || px[1] > 20 || px[2] > 20).count();
        assert!(non_black > 80, "expected rasterized pixels, got {non_black}");
    }

    #[test]
    fn toolbox12_hardware_routing_from_rust_ok() {
        let mut fab = GridFabric::open_cold(std::path::Path::new("k12_cold.k12f")).unwrap();
        let tgt = fab.call_grid("TOOLBOX12", "detect-target", &[
            GridVal::Str("macos".into()), GridVal::Str("aarch64".into()), GridVal::Bool(true), GridVal::Bool(false), GridVal::Bool(false),
        ]).unwrap();
        assert_eq!(tgt.as_str_owned(), "apple-silicon-vt");
        let sp = fab.call_grid("VIDEO12", "build-render-spec", &[
            GridVal::Str("reel-1080p".into()), tgt, GridVal::Int(720), GridVal::Bool(true),
        ]).unwrap();
        let ok = match sp { GridVal::Map(m) => m.get("ok").map(|v| v.as_bool()).unwrap_or(false), _ => false };
        assert!(ok);
    }

    #[test]
    fn vt_abi_probe_ok() {
        let probed = crate::vt_abi::vt_hardware_probe();
        if cfg!(target_os = "macos") {
            assert!(probed, "expected VideoToolbox.framework C-ABI on macOS");
        } else {
            assert!(!probed);
        }
    }

    #[test]
    fn ssrf_redirect_and_rebinding_guard() {
        for bad in ["127.0.0.1", "169.254.169.254", "100.64.0.1", "[::ffff:127.0.0.1]", "[fc00::1]", "0.0.0.0", "10.0.0.1", "192.168.1.1"] {
            assert!(crate::host::is_ssrf_ip_host(bad, false).is_some(), "expected blocked: {bad}");
        }
        assert!(crate::host::is_ssrf_ip_host("127.0.0.1", true).is_none(), "loopback allowed with allow_local=true");
        assert!(crate::host::is_ssrf_ip_host("169.254.169.254", true).is_some(), "metadata always blocked");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = s.read(&mut buf);
                let _ = s.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest/meta-data/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        });
        let r = host_http_fetch_opts(&format!("http://127.0.0.1:{port}/bounce"), None, true, None).to_json();
        let _ = t.join();
        assert!(r.contains("\"ok\":false") && r.contains("blocked_ssrf_host"), "redirect SSRF not blocked: {r}");
    }

    #[test]
    fn sandbox_status_reports_no_self_escalation() {
        let s = crate::sandbox::sandbox_status_json();
        assert!(s.contains("\"ok\":true") && s.contains("\"self_escalation_possible\":false"), "bad sandbox status: {s}");
    }

    #[test]
    fn neon_or_avx2_simd_exact_and_fast() {
        let b = crate::llm::bench_simd_q4_i8();
        assert!(b.contains("\"exact_match\":true"), "SIMD mismatch vs scalar: {b}");
    }

    #[test]
    fn hw_probe_detects_silicon_ok() {
        let p = crate::vt_abi::hw_probe_json();
        assert!(p.contains("\"ok\":true") && p.contains("\"recommended_video_target\""), "bad hw probe: {p}");
        if cfg!(target_os = "macos") {
            assert!(p.contains("\"apple_videotoolbox\":true") && p.contains("\"apple_metal\":true"), "expected Apple silicon probes: {p}");
        }
    }

    #[test]
    fn amx_sgemm_matches_scalar_on_macos() {
        let b = crate::vt_abi::bench_amx_sgemm();
        if cfg!(target_os = "macos") {
            assert!(b.contains("\"available\":true") && b.contains("\"exact_match\":true"), "bad AMX bench: {b}");
        }
    }

    #[test]
    fn speculative_ngram_exact_match() {
        let b = crate::llm::bench_speculative_ngram();
        assert!(b.contains("\"exact_match\":true") && !b.contains("\"accepted\":0,"), "bad spec bench: {b}");
    }

    #[test]
    fn k12f_v6_precompiled_bytecode_roundtrip() {
        let mut fab = GridFabric::default();
        fab.register_source_opts("(grid \"T6\" (sphere 3) (fn sq (x) (* x x)) (test \"t\" (== (sq 7) 49)))", None, None, true).unwrap();
        let packed = fab.pack_fabric();
        assert_eq!(&packed[0..6], b"K12F\x06\x00");
        let mut rel = GridFabric::load_fabric(&packed).expect("k12f v6 load");
        assert!(rel.grids.get("T6").unwrap().compiled, "grid should reload precompiled");
        assert_eq!(rel.call_grid("T6", "sq", &[GridVal::Int(9)]).unwrap().as_i64(), 81);
    }

    #[test]
    fn k12_universal_container_roundtrip_and_tamper_detect() {
        let raw = b"hello universal k12 format 8888x".repeat(4);
        let (k, _, _, sp) = crate::vm::k12_kind_for("note.md", &raw);
        assert_eq!(k, 3);
        let mut pkg = crate::vm::k12_pack_bytes(&raw, k, sp, "{\"name\":\"note.md\"}");
        let (uk, usp, meta, _, out) = crate::vm::k12_unpack_bytes(&pkg).expect("k12 unpack");
        assert_eq!((uk, usp, out), (k, sp, raw));
        assert!(meta.contains("note.md"));
        pkg[30] ^= 0xff;
        assert!(crate::vm::k12_unpack_bytes(&pkg).is_err(), "tampered .k12 must fail sha256");
    }

    #[test]
    fn amx_batched_prefill_matches_cpu() {
        let (batch, in_dim, out_dim) = (8usize, 64usize, 32usize);
        let rb = in_dim / 2;
        let mut q4 = vec![0u8; out_dim * rb];
        for (i, b) in q4.iter_mut().enumerate() { *b = ((i * 7 + 3) % 16) as u8 | ((((i * 5 + 9) % 16) as u8) << 4); }
        let sc: Vec<f32> = (0..out_dim).map(|i| 0.02 + (i as f32) * 0.001).collect();
        let bias: Vec<f32> = (0..out_dim).map(|i| (i as f32 - 16.0) * 0.01).collect();
        let lora_a: Vec<f32> = (0..8 * in_dim).map(|i| ((i % 7) as f32 - 3.0) * 0.01).collect();
        let lora_b: Vec<f32> = (0..out_dim * 8).map(|i| ((i % 5) as f32 - 2.0) * 0.01).collect();
        let xs: Vec<f32> = (0..batch * in_dim).map(|i| ((i % 19) as f32 - 9.0) * 0.05).collect();
        let mut qxs: Vec<crate::llm::QuantX> = (0..batch).map(|_| crate::llm::QuantX::new(in_dim)).collect();
        for b in 0..batch { qxs[b].pack_q4(&xs[b * in_dim..(b + 1) * in_dim]); }
        let mut outs = vec![0.0f32; batch * out_dim];
        crate::llm::q4_lora_matmul_batch(&q4, &sc, Some(&bias), &lora_a, &lora_b, &xs, &qxs, &mut outs, batch, in_dim, out_dim, None, false);
        let mut y_ref = vec![0.0f32; out_dim];
        for b in 0..batch {
            ref_q4_lora_matvec(&q4, &sc, Some(&bias), &lora_a, &lora_b, &xs[b * in_dim..(b + 1) * in_dim], &mut y_ref, in_dim);
            for r in 0..out_dim {
                assert!((outs[b * out_dim + r] - y_ref[r]).abs() < 0.05, "mismatch b={b} r={r}: {} vs {}", outs[b * out_dim + r], y_ref[r]);
            }
        }
    }

    #[test]
    fn rs12_nat_native_jit_exec_matches_exact() {
        let bj = crate::vt_abi::bench_jit_native();
        assert!(bj.contains("\"exact_match\":true") && bj.contains("\"sample_6x7\":42"), "bad jit bench: {bj}");
        #[cfg(target_arch = "aarch64")] let bad: &[u8] = &[0x01, 0x00, 0x00, 0xd4, 0xc0, 0x03, 0x5f, 0xd6];
        #[cfg(target_arch = "x86_64")] let bad: &[u8] = &[0x0f, 0x05, 0xc3];
        assert!(crate::vt_abi::jit_exec_i64_2(bad, 1, 2).is_err(), "syscall/svc must be rejected by JIT");
    }

    #[test]
    fn proxy_extract_blocks_and_sse_framing_ok() {
        let (p1, s1, k1) = crate::extract_proxy_prompt(r#"{"messages":[{"role":"user","content":"What is 25% of 400?"}]}"#);
        assert_eq!(p1, "What is 25% of 400?");
        assert!(!s1 && !k1);

        let (p2, s2, k2) = crate::extract_proxy_prompt(r#"{"stream":true,"messages":[{"role":"user","content":[{"type":"text","text":"hi "},{"type":"text","text":"there"}]}]}"#);
        assert_eq!(p2, "hi \nthere");
        assert!(s2 && !k2);

        let (_, s3, k3) = crate::extract_proxy_prompt(r#"{"stream":true,"messages":[{"role":"user","content":[{"type":"tool_result","content":"What is 18% of 2450?"}]}]}"#);
        assert!(s3 && k3);

        let sse_a = crate::format_k12_sse(true, "441");
        assert!(sse_a.contains("event: message_start") && sse_a.contains("\"text\":\"441\"") && sse_a.contains("event: message_stop"));

        let sse_o = crate::format_k12_sse(false, "441");
        assert!(sse_o.contains("chat.completion.chunk") && sse_o.contains("\"content\":\"441\"") && sse_o.contains("data: [DONE]"));
    }

    #[test]
    fn media_probe_parses_wav_and_mp4_zero_ffprobe() {
        // Synthesized 0.5s 16 kHz mono 16-bit PCM WAV
        let wav = crate::voice::encode_wav_pcm16(&vec![0.0f32; 8000], 16_000);
        let js_w = crate::voice::probe_media_bytes(&wav, wav.len() as u64).expect("wav probe");
        assert!(js_w.contains("\"format\":\"wav\"") && js_w.contains("\"sample_rate\":16000") && js_w.contains("\"channels\":1") && js_w.contains("\"duration_s\":0.5") && js_w.contains("\"zero_ffprobe\":true"), "{js_w}");

        // Minimal ISO BMFF MP4 (ftyp + moov/mvhd v0 timescale=1000 duration=2500 -> 2.5s)
        let mut mp4 = Vec::new();
        mp4.extend_from_slice(&20u32.to_be_bytes());
        mp4.extend_from_slice(b"ftypisom\x00\x00\x02\x00isom");
        let mut mvhd = vec![0u8; 28];
        mvhd[0..4].copy_from_slice(&28u32.to_be_bytes());
        mvhd[4..8].copy_from_slice(b"mvhd");
        mvhd[20..24].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[24..28].copy_from_slice(&2500u32.to_be_bytes());
        mp4.extend_from_slice(&((8 + mvhd.len()) as u32).to_be_bytes());
        mp4.extend_from_slice(b"moov");
        mp4.extend_from_slice(&mvhd);
        let js_m = crate::voice::probe_media_bytes(&mp4, mp4.len() as u64).expect("mp4 probe");
        assert!(js_m.contains("\"format\":\"mp4\"") && js_m.contains("\"brand\":\"isom\"") && js_m.contains("\"duration_s\":2.5"), "{js_m}");
    }

    #[test]
    fn vm_enforces_br12_net_b_only_egress() {
        let mut fab = GridFabric::default();
        fab.register_source_opts(r#"(grid "BR12_NET_B" (sphere 7) (conduits) (fn ok () true))"#, None, None, true).unwrap();
        fab.register_source_opts(r#"(grid "ROGUE12" (sphere 9) (conduits) (fn try-fetch () (http-fetch "http://127.0.0.1:1/x")))"#, None, None, true).unwrap();
        let res = fab.call_grid("ROGUE12", "try-fetch", &[]).expect("blocked map");
        let js = res.to_json();
        assert!(js.contains("egress_denied_use_BR12_NET_B") && js.contains("\"ok\":false"), "{js}");
    }

    #[test]
    fn media_trim_wav_lossless_exact() {
        let wav = crate::voice::encode_wav_pcm16(&vec![0.1f32; 32_000], 16_000); // 2.0s
        let tin = std::env::temp_dir().join("k12_ut_trim_in.wav");
        let tout = std::env::temp_dir().join("k12_ut_trim_out.wav");
        std::fs::write(&tin, &wav).unwrap();
        let js = crate::voice::trim_media_lossless(&tin, &tout, 0.5, 0.75).expect("trim wav");
        assert!(js.contains("\"zero_ffmpeg\":true") && js.contains("\"duration_s\":0.75"), "{js}");
        let pr = crate::voice::probe_media_container(&tout).expect("probe trimmed");
        let _ = std::fs::remove_file(&tin);
        let _ = std::fs::remove_file(&tout);
        assert!(pr.contains("\"duration_s\":0.75") && pr.contains("\"sample_rate\":16000"), "{pr}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn metal_matmul_matches_cpu_parity() {
        let (t_cur, in_d, out_d) = (32usize, 64usize, 48usize);
        let x: Vec<f32> = (0..t_cur * in_d).map(|i| ((i % 29) as f32 - 14.0) * 0.03).collect();
        let w: Vec<f32> = (0..out_d * in_d).map(|i| ((i % 23) as f32 - 11.0) * 0.03).collect();
        let b: Vec<f32> = (0..out_d).map(|i| (i as f32) * 0.01).collect();
        let mut y_cpu = vec![0.0f32; t_cur * out_d];
        for t in 0..t_cur {
            for o in 0..out_d {
                let acc = b[o] + crate::voice::dot_f32(&x[t * in_d..(t + 1) * in_d], &w[o * in_d..(o + 1) * in_d]);
                y_cpu[t * out_d + o] = acc / (1.0 + (-acc).exp());
            }
        }
        let mut y_gpu = vec![0.0f32; t_cur * out_d];
        crate::metal::matmul_gpu(&x, &w, &b, &mut y_gpu, t_cur, in_d, out_d, 2, false).expect("metal matmul");
        let max_err = y_cpu.iter().zip(y_gpu.iter()).map(|(a, c)| (a - c).abs()).fold(0.0f32, f32::max);
        assert!(max_err < 1e-3, "max_err={max_err}");
    }

    #[test]
    fn verify_grids_work_stealing_and_timings() {
        let mut fab = GridFabric::default();
        for i in 0..6 {
            let src = format!("(grid \"WS{i}\" (sphere 1) (conduits) (fn f () (+ {i} 1)) (test \"t{i}\" (== (f) {})))", i + 1);
            fab.register_source_opts(&src, None, None, true).unwrap();
        }
        fab.blobs.insert("b0".into(), std::sync::Arc::new(vec![7u8; 256]));
        let rep = fab.verify_all();
        assert!(rep.ok && rep.passed == 6 && rep.failed == 0);
        assert_eq!(rep.timings_ms.len(), 6);
        assert!(rep.timings_ms.windows(2).all(|w| w[0].1 >= w[1].1));
    }

    #[test]
    fn replicate_verified_sha_matches_and_skips() {
        let mut fab = GridFabric::default();
        fab.register_source_opts(r#"(grid "RP1" (sphere 1) (conduits) (fn ok () true) (test "t" (ok)))"#, None, None, true).unwrap();
        let data = vec![42u8; 512];
        fab.blobs.insert("arc_blob".into(), std::sync::Arc::new(data.clone()));
        let packed = fab.pack_fabric();
        let sha = crate::vm::sha256_bytes_hex(&packed);
        assert_eq!(sha.len(), 64);
        let rel = GridFabric::load_fabric(&packed).expect("reload");
        assert_eq!(rel.blobs.get("arc_blob").map(|b| b.as_slice()), Some(data.as_slice()));
        let mut rel2 = GridFabric::load_fabric(&packed).expect("reload2");
        assert_eq!(Some(sha.as_str()), Some(crate::vm::sha256_bytes_hex(&packed).as_str()));
        assert!(rel2.verify_all().ok);
    }

    #[test]
    fn fuzzy_scan_matches_fz12_semantics() {
        let mut fab = GridFabric::default();
        fab.word_lexicon.words = vec!["unified".into(), "grid".into(), "memory".into(), "deduplicates".into()];
        fab.register_source_opts(
            r#"(grid "FZT" (sphere 1) (conduits) (fn run (qts exps em ks) (fuzzy-scan qts exps em ks)))"#,
            None, None, true,
        ).unwrap();
        let mut em = std::collections::BTreeMap::new();
        let mut r1 = std::collections::BTreeMap::new();
        r1.insert("raw_text".into(), crate::vm::GridVal::Str("stockfish chess nnue engine".into()));
        r1.insert("sphere".into(), crate::vm::GridVal::Int(4));
        em.insert("k_chess".into(), crate::vm::GridVal::map(r1));
        let mut r2 = std::collections::BTreeMap::new();
        r2.insert("word_ids".into(), crate::vm::GridVal::list(vec![0, 1, 2, 3].into_iter().map(crate::vm::GridVal::Int).collect()));
        r2.insert("sphere".into(), crate::vm::GridVal::Int(1));
        em.insert("k_test".into(), crate::vm::GridVal::map(r2));
        let ks = crate::vm::GridVal::list(vec![crate::vm::GridVal::Str("k_chess".into()), crate::vm::GridVal::Str("k_test".into())]);
        let emv = crate::vm::GridVal::map(em);

        // Typo match stokfish -> stockfish
        let typo = fab.call_grid("FZT", "run", &[
            crate::vm::GridVal::list(vec![crate::vm::GridVal::Str("stokfish".into())]),
            crate::vm::GridVal::list(vec![]),
            emv.clone(), ks.clone(),
        ]).unwrap().to_json();
        assert!(typo.contains("\"key\":\"k_chess\"") && typo.contains("\"fh\":1"), "{typo}");

        // Exact + word_ids decode
        let exact = fab.call_grid("FZT", "run", &[
            crate::vm::GridVal::list(vec![crate::vm::GridVal::Str("deduplicating".into()), crate::vm::GridVal::Str("memory".into())]),
            crate::vm::GridVal::list(vec![]),
            emv.clone(), ks.clone(),
        ]).unwrap().to_json();
        assert!(exact.contains("\"key\":\"k_test\"") && exact.contains("unified grid memory deduplicates"), "{exact}");

        // Zero false positive
        let zero = fab.call_grid("FZT", "run", &[
            crate::vm::GridVal::list(vec![crate::vm::GridVal::Str("xylophone".into()), crate::vm::GridVal::Str("penguin".into()), crate::vm::GridVal::Str("glacier".into())]),
            crate::vm::GridVal::list(vec![]),
            emv, ks,
        ]).unwrap().to_json();
        assert_eq!(zero, "[]");
    }

    #[test]
    fn fuzzy_maxsim_matches_fz12_semantics() {
        let mut fab = GridFabric::default();
        fab.register_source_opts(
            r#"(grid "FXM" (sphere 1) (conduits) (fn ms (qts dts exps kl pl tl) (fuzzy-maxsim qts dts exps kl pl tl)))"#,
            None, None, true,
        ).unwrap();
        let res = fab.call_grid("FXM", "ms", &[
            crate::vm::GridVal::list(vec![crate::vm::GridVal::Str("stokfish".into()), crate::vm::GridVal::Str("chess".into())]),
            crate::vm::GridVal::list(vec![crate::vm::GridVal::Str("stockfish".into()), crate::vm::GridVal::Str("chess".into()), crate::vm::GridVal::Str("nnue".into())]),
            crate::vm::GridVal::list(vec![crate::vm::GridVal::Str("nnue".into())]),
            crate::vm::GridVal::Str("ch12_chess".into()),
            crate::vm::GridVal::Str("chess".into()),
            crate::vm::GridVal::Str("stockfish chess nnue".into()),
        ]).unwrap().to_json();
        assert!(res.contains("\"ex\":1") && res.contains("\"fz\":1") && res.contains("\"eh\":1") && res.contains("\"cov\":1"), "{res}");
        // Verify phrase_low >= 4 txt bonus and key_low >= 3 bonus are applied (avg >= 0.775, +0.35 +0.40 +0.14 = > 1.6)
        let m = crate::vm::json_parse(&res).unwrap();
        let ms_val = match m {
            crate::vm::GridVal::Map(mp) => mp.get("ms").map(|v| v.as_f64()).unwrap_or(0.0),
            _ => 0.0,
        };
        assert!(ms_val > 1.6, "expected ms > 1.6, got {ms_val}");
    }

    #[test]
    fn http_fetch_uses_native_tcp_zero_curl() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let ln = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = ln.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            if let Ok((mut s, _)) = ln.accept() {
                let mut req = [0u8; 512];
                let _ = s.read(&mut req);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: text/plain\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n");
            }
        });
        let mut fab = GridFabric::default();
        let url = format!("http://127.0.0.1:{port}/chunked");
        let (eff, raw) = crate::host::curl_fetch_checked(&url, None, "K12-Test/1.0", &[], "=http,https", true, "5", "65536", true, Some(&mut fab)).expect("native tcp fetch");
        let _ = h.join();
        assert_eq!(eff, url);
        let txt = String::from_utf8_lossy(&raw);
        assert!(txt.starts_with("HTTP/1.1 200 OK\r\n") && txt.ends_with("\r\n\r\nhello world"), "{txt}");
    }
}
