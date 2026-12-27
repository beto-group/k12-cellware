//! K12 Pure-Grid Microkernel (`k12_pure` v2) — ZERO domain logic, ZERO external crates, ZERO Cargo.
//! Stage-0 bootstrap compiled directly via `rustc` (binary default, library with `--cfg k12_lib`).
//! Delegates portable VM execution to `vm.rs` and OS I/O to `host.rs`.
#[cfg_attr(k12_lib, allow(dead_code))]
mod vm;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(k12_lib, allow(dead_code))]
mod host;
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
        c"k12-pure-v0.5.4-arm64".as_ptr()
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
fn main() {
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use crate::host::{default_cold_path, handle_http_io, serve_loop, serve_with_tls_plugin};
    use crate::vm::{GridFabric, GridVal};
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
        "--pack-public" => {
            let (Some(in_cold), Some(out_cold)) = (args.get(2), args.get(3)) else {
                eprintln!("Usage: k12_pure --pack-public <in_cold> <out_cold>");
                std::process::exit(2);
            };
            let fab = match GridFabric::open_cold(Path::new(in_cold)) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let bytes = fab.pack_fabric_public();
            let out_p = Path::new(out_cold);
            if let Some(parent) = out_p.parent() {
                if !parent.as_os_str().is_empty() { let _ = fs::create_dir_all(parent); }
            }
            let tmp = out_p.with_extension("k12f.pub.tmp");
            if let Err(e) = fs::write(&tmp, &bytes).and_then(|_| fs::rename(&tmp, out_p)) {
                eprintln!("PACK_PUBLIC_ERR: {e}");
                std::process::exit(1);
            }
            println!("{{\"ok\":true,\"grids\":{},\"bytes\":{}}}", fab.grids.len(), bytes.len());
        }
        "--emit-files" => {
            let mut cold = default_cold_path();
            let mut pos_args = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cold" && i + 1 < args.len() { cold = PathBuf::from(&args[i+1]); i += 2; continue; }
                pos_args.push(args[i].clone()); i += 1;
            }
            if pos_args.len() < 3 {
                eprintln!("Usage: k12_pure --emit-files <GRID> <FN> <OUT_DIR> [--cold <file>]");
                std::process::exit(2);
            }
            let mut fab = match GridFabric::open_cold(&cold) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let out_dir = Path::new(&pos_args[2]);
            let val = match fab.call_grid(&pos_args[0], &pos_args[1], &[]) {
                Ok(v) => v,
                Err(e) => { eprintln!("EMIT_CALL_ERR: {e}"); std::process::exit(1); }
            };
            let GridVal::Map(files) = val else {
                eprintln!("EMIT_TYPE_ERR: expected map of relpath -> content");
                std::process::exit(1);
            };
            let mut count = 0usize;
            for (rel, content) in files.iter() {
                if !safe_relpath(&rel) {
                    eprintln!("EMIT_PATH_ERR: unsafe relpath '{rel}'");
                    std::process::exit(1);
                }
                let dest = out_dir.join(&rel);
                if let Some(parent) = dest.parent() {
                    if let Err(e) = fs::create_dir_all(parent) { eprintln!("EMIT_MKDIR_ERR: {e}"); std::process::exit(1); }
                }
                if let Err(e) = fs::write(&dest, content.as_str_owned().as_bytes()) {
                    eprintln!("EMIT_WRITE_ERR: {}: {e}", dest.display());
                    std::process::exit(1);
                }
                count += 1;
            }
            println!("{{\"ok\":true,\"files\":{count}}}");
        }
        "--verify-all" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let rep = fab.verify_all();
            let packed = fab.pack_fabric();
            let mut rel = match GridFabric::load_fabric(&packed) { Ok(r) => r, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let rep2 = rel.verify_all();
            let ok = rep.ok && rep2.ok;
            println!("{{\"ok\":{},\"runtime\":\"k12-pure-v3.0\",\"k12f_ver\":5,\"grids\":{},\"blobs\":{},\"passed\":{},\"failed\":{},\"reloaded_passed\":{},\"reloaded_failed\":{},\"raw_total_bytes\":{},\"max_capsule_bytes\":{},\"k12f_bytes\":{},\"source_lexicon\":{},\"word_lexicon\":{}}}",
                ok, rep.grids, fab.blobs.len(), rep.passed, rep.failed, rep2.passed, rep2.failed, rep.raw_total_bytes, rep.max_capsule_bytes, packed.len(), fab.lexicon.stats_val().to_json(), fab.word_lexicon.stats_val().to_json());
            if !ok { eprintln!("FAILURES: {:?} {:?}", rep.failures, rep2.failures); std::process::exit(1); }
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
        "--show" => {
            let Some(gid) = args.get(2) else { eprintln!("Usage: k12_pure --show <GRID> [cold]"); std::process::exit(2); };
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
            fab.blobs.insert(id.clone(), raw);
            if let Err(e) = fab.save_cold(&p) { eprintln!("SAVE_ERR: {e}"); std::process::exit(1); }
            println!("{{\"ok\":true,\"id\":\"{id}\",\"bytes\":{sz}}}");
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
        "--batch" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(default_cold_path);
            let mut fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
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
                        _ => "{\"ok\":false,\"error\":\"unknown_op\"}".into(),
                    },
                    _ => "{\"ok\":false,\"error\":\"bad_json\"}".into(),
                };
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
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
            let fab = match GridFabric::open_cold(&p) { Ok(f) => f, Err(e) => { eprintln!("{e}"); std::process::exit(1); } };
            let listener = match TcpListener::bind(("127.0.0.1", port)) { Ok(l) => l, Err(e) => { eprintln!("BIND_ERR: {e}"); std::process::exit(1); } };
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
            eprintln!("Usage: k12_pure [--seed <dir> <cold> | --pack-public <in> <out> | --emit-files <G> <F> <dir> | --run <G> <F> [args...] | --verify-all [cold] | --chat <p> | --call <G> <F> [args...] | --define <G> <SP> <SRC> | --mcp [cold] | --serve <port> [cold] | --serve-http-stdio [cold] | --serve-tls-plugin <cmd> <port> <cert> <key> [cold] | --serve-tls <port> <cert> <key> [cold]]");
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
        assert_eq!(u16::from_le_bytes([packed[4], packed[5]]), 5);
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
        assert_eq!(rel.grids.get("MC12").unwrap().data.get("require_lease").map(|v| v.as_bool()), Some(false), "public require_lease must be false");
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
}
