//! Safe, panic-catching C-ABI FFI bindings for `trove-memory`.
//!
//! Every exported `extern "C"` function wraps its body in `std::panic::catch_unwind`
//! so Rust panics never unwind across the FFI boundary, and returns JSON envelopes
//! `{"ok": true, "data": ...}` or `{"ok": false, "error": {"code", "status", "message"}}`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::json;
use trove_memory::{
    HybridSearchQuery, MemoryError, MemoryInput, MemoryStore, SyncDelta, DEFAULT_NAMESPACE,
};

/// Opaque thread-safe handle passed across the C ABI.
pub struct TroveHandle {
    store: Arc<Mutex<MemoryStore>>,
}

#[derive(Debug, Deserialize)]
struct RecallRequest {
    #[serde(default = "default_ns")]
    namespace: String,
    query: String,
    #[serde(default = "default_recall_chars")]
    max_chars: usize,
}

#[derive(Debug, Deserialize)]
struct DreamRequest {
    #[serde(default = "default_ns")]
    namespace: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    source_title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SyncExportRequest {
    #[serde(default)]
    since_seq: i64,
    #[serde(default)]
    namespace: Option<String>,
}

fn default_ns() -> String {
    DEFAULT_NAMESPACE.to_string()
}

fn default_recall_chars() -> usize {
    4_000
}

fn to_c_string(s: String) -> *mut c_char {
    let sanitized = s.replace('\0', "");
    match CString::new(sanitized) {
        Ok(c) => c.into_raw(),
        Err(_) => CString::new(r#"{"ok":false,"error":{"code":"encoding_error","status":500,"message":"failed to encode C string"}}"#)
            .expect("static fallback JSON contains no NUL")
            .into_raw(),
    }
}

fn ok_envelope<T: Serialize>(data: &T) -> *mut c_char {
    match serde_json::to_string(&json!({ "ok": true, "data": data })) {
        Ok(s) => to_c_string(s),
        Err(e) => err_envelope("serialization_error", 500, &e.to_string()),
    }
}

fn err_envelope(code: &str, status: u16, message: &str) -> *mut c_char {
    let payload = json!({
        "ok": false,
        "error": {
            "code": code,
            "status": status,
            "message": message,
        }
    });
    to_c_string(payload.to_string())
}

fn mem_err_envelope(err: &MemoryError) -> *mut c_char {
    err_envelope(err.code(), err.http_status(), &err.message())
}

/// Safely read a nullable C string into a Rust `String`.
///
/// # Safety
/// `ptr` must either be null or point to a valid NUL-terminated UTF-8 C string.
unsafe fn read_c_str(ptr: *const c_char) -> Result<Option<String>, &'static str> {
    if ptr.is_null() {
        return Ok(None);
    }
    let cstr = CStr::from_ptr(ptr);
    cstr.to_str()
        .map(|s| Some(s.to_string()))
        .map_err(|_| "invalid UTF-8 string passed across FFI")
}

/// Safely execute a closure with a locked `MemoryStore` inside `catch_unwind`.
///
/// # Safety
/// `handle` must be null or a valid pointer created by `trove_open` and not yet freed by `trove_close`.
unsafe fn with_store<F, T>(handle: *mut TroveHandle, f: F) -> *mut c_char
where
    F: FnOnce(&mut MemoryStore) -> Result<T, MemoryError>,
    T: Serialize,
{
    let result = catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return err_envelope("invalid_handle", 400, "handle must not be null");
        }
        let h = &*handle;
        let mut guard = match h.store.lock() {
            Ok(g) => g,
            Err(_) => return err_envelope("lock_poisoned", 500, "internal store mutex poisoned"),
        };
        match f(&mut guard) {
            Ok(data) => ok_envelope(&data),
            Err(err) => mem_err_envelope(&err),
        }
    }));

    match result {
        Ok(ptr) => ptr,
        Err(_) => err_envelope("panic", 500, "internal panic caught at FFI boundary"),
    }
}

/// Open a Trove SQLite WAL database at `db_path` (or in-memory when `db_path` is NULL or `":memory:"`).
///
/// # Safety
/// `db_path` must be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn trove_open(db_path: *const c_char) -> *mut TroveHandle {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let path_opt = read_c_str(db_path).ok().flatten();
        let store = match path_opt.as_deref() {
            None | Some("") | Some(":memory:") => MemoryStore::open_memory(),
            Some(path) => MemoryStore::open(Path::new(path)),
        };
        match store {
            Ok(s) => Box::into_raw(Box::new(TroveHandle {
                store: Arc::new(Mutex::new(s)),
            })),
            Err(_) => std::ptr::null_mut(),
        }
    }));
    res.unwrap_or(std::ptr::null_mut())
}

/// Close and free a `TroveHandle` created by `trove_open`.
///
/// # Safety
/// `handle` must be null or a pointer returned by `trove_open` that has not already been closed.
#[no_mangle]
pub unsafe extern "C" fn trove_close(handle: *mut TroveHandle) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !handle.is_null() {
            drop(Box::from_raw(handle));
        }
    }));
}

/// Store a memory node from a JSON-serialized `MemoryInput`.
///
/// # Safety
/// `handle` must be valid (or null) and `input_json` must be a valid NUL-terminated UTF-8 string (or null).
#[no_mangle]
pub unsafe extern "C" fn trove_remember_json(
    handle: *mut TroveHandle,
    input_json: *const c_char,
) -> *mut c_char {
    with_store(handle, |store| {
        let raw = read_c_str(input_json)
            .map_err(MemoryError::validation)?
            .ok_or_else(|| MemoryError::validation("input_json must not be null"))?;
        let input: MemoryInput = serde_json::from_str(&raw)
            .map_err(|e| MemoryError::validation(format!("invalid MemoryInput JSON: {e}")))?;
        store.remember(&input)
    })
}

/// Run hybrid RRF search from a JSON-serialized `HybridSearchQuery`.
///
/// # Safety
/// `handle` must be valid (or null) and `query_json` must be a valid NUL-terminated UTF-8 string (or null).
#[no_mangle]
pub unsafe extern "C" fn trove_search_json(
    handle: *mut TroveHandle,
    query_json: *const c_char,
) -> *mut c_char {
    with_store(handle, |store| {
        let raw = read_c_str(query_json)
            .map_err(MemoryError::validation)?
            .ok_or_else(|| MemoryError::validation("query_json must not be null"))?;
        let query: HybridSearchQuery = serde_json::from_str(&raw)
            .map_err(|e| MemoryError::validation(format!("invalid HybridSearchQuery JSON: {e}")))?;
        store.hybrid_search(&query)
    })
}

/// Assemble a budgeted `RecallPack` from JSON `{"namespace", "query", "max_chars"}`.
///
/// # Safety
/// `handle` must be valid (or null) and `req_json` must be a valid NUL-terminated UTF-8 string (or null).
#[no_mangle]
pub unsafe extern "C" fn trove_recall_json(
    handle: *mut TroveHandle,
    req_json: *const c_char,
) -> *mut c_char {
    with_store(handle, |store| {
        let raw = read_c_str(req_json)
            .map_err(MemoryError::validation)?
            .ok_or_else(|| MemoryError::validation("req_json must not be null"))?;
        let req: RecallRequest = serde_json::from_str(&raw)
            .map_err(|e| MemoryError::validation(format!("invalid recall request JSON: {e}")))?;
        store.recall_pack(&req.namespace, &req.query, req.max_chars)
    })
}

/// Fetch the synthesized `UserProfile` for `namespace_name` (NULL/empty -> `"default"`).
///
/// # Safety
/// `handle` must be valid (or null) and `namespace_name` must be null or a valid UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn trove_profile_json(
    handle: *mut TroveHandle,
    namespace_name: *const c_char,
) -> *mut c_char {
    with_store(handle, |store| {
        let ns = read_c_str(namespace_name)
            .map_err(MemoryError::validation)?
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(default_ns);
        store.get_profile(&ns)
    })
}

/// Fetch the full `GraphView` for `namespace_name` (NULL/empty -> `"default"`).
///
/// # Safety
/// `handle` must be valid (or null) and `namespace_name` must be null or a valid UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn trove_graph_json(
    handle: *mut TroveHandle,
    namespace_name: *const c_char,
) -> *mut c_char {
    with_store(handle, |store| {
        let ns = read_c_str(namespace_name)
            .map_err(MemoryError::validation)?
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(default_ns);
        store.get_graph(&ns)
    })
}

/// Run dreaming consolidation from JSON `{"namespace", "text"?, "source_title"?}`.
///
/// # Safety
/// `handle` must be valid (or null) and `req_json` must be null or a valid UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn trove_dream_json(
    handle: *mut TroveHandle,
    req_json: *const c_char,
) -> *mut c_char {
    with_store(handle, |store| {
        let req = match read_c_str(req_json).map_err(MemoryError::validation)? {
            None => DreamRequest {
                namespace: default_ns(),
                text: None,
                source_title: None,
            },
            Some(raw) if raw.trim().is_empty() => DreamRequest {
                namespace: default_ns(),
                text: None,
                source_title: None,
            },
            Some(raw) => serde_json::from_str(&raw)
                .map_err(|e| MemoryError::validation(format!("invalid dream request JSON: {e}")))?,
        };
        match req.text {
            Some(text) if !text.trim().is_empty() => {
                let source = req.source_title.as_deref().unwrap_or("ffi-dream");
                store.dream_text(&req.namespace, &text, source)
            }
            _ => store.dream(&req.namespace),
        }
    })
}

/// Export Lamport sync changelog entries from JSON `{"since_seq", "namespace"?}`.
///
/// # Safety
/// `handle` must be valid (or null) and `req_json` must be null or a valid UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn trove_sync_export_json(
    handle: *mut TroveHandle,
    req_json: *const c_char,
) -> *mut c_char {
    with_store(handle, |store| {
        let req = match read_c_str(req_json).map_err(MemoryError::validation)? {
            None => SyncExportRequest {
                since_seq: 0,
                namespace: None,
            },
            Some(raw) if raw.trim().is_empty() => SyncExportRequest {
                since_seq: 0,
                namespace: None,
            },
            Some(raw) => serde_json::from_str(&raw).map_err(|e| {
                MemoryError::validation(format!("invalid sync export request JSON: {e}"))
            })?,
        };
        store.export_sync_since(req.since_seq, req.namespace.as_deref())
    })
}

/// Apply an incoming `SyncDelta` JSON payload idempotently.
///
/// # Safety
/// `handle` must be valid (or null) and `delta_json` must be a valid UTF-8 C string (or null).
#[no_mangle]
pub unsafe extern "C" fn trove_sync_import_json(
    handle: *mut TroveHandle,
    delta_json: *const c_char,
) -> *mut c_char {
    with_store(handle, |store| {
        let raw = read_c_str(delta_json)
            .map_err(MemoryError::validation)?
            .ok_or_else(|| MemoryError::validation("delta_json must not be null"))?;
        let delta: SyncDelta = serde_json::from_str(&raw)
            .map_err(|e| MemoryError::validation(format!("invalid SyncDelta JSON: {e}")))?;
        store.apply_sync_delta(&delta)
    })
}

/// Free a UTF-8 JSON string previously returned by any `trove_*_json` function.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by this crate that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn trove_free_string(ptr: *mut c_char) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !ptr.is_null() {
            drop(CString::from_raw(ptr));
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    unsafe fn take_json(ptr: *mut c_char) -> Value {
        assert!(!ptr.is_null());
        let s = CStr::from_ptr(ptr).to_str().unwrap().to_string();
        trove_free_string(ptr);
        serde_json::from_str(&s).unwrap()
    }

    #[test]
    fn full_ffi_lifecycle_remember_search_recall_profile_graph_dream_and_sync() {
        unsafe {
            let mem_path = CString::new(":memory:").unwrap();
            let h1 = trove_open(mem_path.as_ptr());
            assert!(!h1.is_null());

            // 1. Remember
            let input = CString::new(
                r#"{"namespace":"default","class":"decision","title":"Use SQLite WAL","content":"Backend uses SQLite WAL for single-file persistence.","tags":["sqlite","storage"]}"#,
            )
            .unwrap();
            let resp = take_json(trove_remember_json(h1, input.as_ptr()));
            assert_eq!(resp["ok"], true);
            assert_eq!(resp["data"]["title"], "Use SQLite WAL");

            // 2. Search
            let q = CString::new(r#"{"query":"SQLite WAL persistence","namespace":"default"}"#)
                .unwrap();
            let sresp = take_json(trove_search_json(h1, q.as_ptr()));
            assert_eq!(sresp["ok"], true);
            assert_eq!(sresp["data"].as_array().unwrap().len(), 1);

            // 3. Recall
            let rreq =
                CString::new(r#"{"namespace":"default","query":"SQLite WAL","max_chars":2000}"#)
                    .unwrap();
            let rresp = take_json(trove_recall_json(h1, rreq.as_ptr()));
            assert_eq!(rresp["ok"], true);
            assert!(!rresp["data"]["context"].as_str().unwrap().is_empty());

            // 4. Profile
            let presp = take_json(trove_profile_json(h1, std::ptr::null()));
            assert_eq!(presp["ok"], true);
            assert!(!presp["data"]["static_facts"].as_array().unwrap().is_empty());

            // 5. Dream text extraction + consolidation
            let dreq = CString::new(
                r#"{"namespace":"default","text":"- Preference: Always use cargo clippy with -D warnings #rust\n- Decision: Backend switched from MySQL to SQLite WAL for single-file persistence","source_title":"chat"}"#,
            )
            .unwrap();
            let dresp = take_json(trove_dream_json(h1, dreq.as_ptr()));
            assert_eq!(dresp["ok"], true);
            assert!(!dresp["data"]["extracted_memories"]
                .as_array()
                .unwrap()
                .is_empty());

            // 6. Graph view
            let ns = CString::new("default").unwrap();
            let gresp = take_json(trove_graph_json(h1, ns.as_ptr()));
            assert_eq!(gresp["ok"], true);
            assert!(gresp["data"]["stats"]["node_count"].as_u64().unwrap() >= 2);

            // 7. Sync export from h1 -> import into h2
            let exp_req = CString::new(r#"{"since_seq":0}"#).unwrap();
            let exp = take_json(trove_sync_export_json(h1, exp_req.as_ptr()));
            assert_eq!(exp["ok"], true);
            let delta_str = serde_json::to_string(&exp["data"]).unwrap();
            let delta_c = CString::new(delta_str).unwrap();

            let h2 = trove_open(std::ptr::null());
            assert!(!h2.is_null());
            let imp = take_json(trove_sync_import_json(h2, delta_c.as_ptr()));
            assert_eq!(imp["ok"], true);
            assert!(imp["data"]["applied"].as_u64().unwrap() >= 1);

            // Second import is idempotent
            let imp2 = take_json(trove_sync_import_json(h2, delta_c.as_ptr()));
            assert_eq!(imp2["ok"], true);
            assert_eq!(imp2["data"]["applied"].as_u64().unwrap(), 0);

            trove_close(h1);
            trove_close(h2);
        }
    }

    #[test]
    fn null_pointers_and_bad_json_return_clean_error_envelopes() {
        unsafe {
            let err1 = take_json(trove_profile_json(std::ptr::null_mut(), std::ptr::null()));
            assert_eq!(err1["ok"], false);
            assert_eq!(err1["error"]["code"], "invalid_handle");

            let h = trove_open(std::ptr::null());
            let bad = CString::new("{not valid json").unwrap();
            let err2 = take_json(trove_remember_json(h, bad.as_ptr()));
            assert_eq!(err2["ok"], false);
            assert_eq!(err2["error"]["status"], 400);

            trove_free_string(std::ptr::null_mut());
            trove_close(std::ptr::null_mut());
            trove_close(h);
        }
    }
}
