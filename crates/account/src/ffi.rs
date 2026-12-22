use crate::{Post, Settings, run, run_with};
use serde::Deserialize;
use serde_json::json;
use std::{
    ffi::{CStr, CString, c_char},
    path::Path,
};
type Callback = unsafe extern "C" fn(*const c_char, *const u8, usize, *mut u8, usize) -> isize;

#[derive(Deserialize)]
struct Request {
    op: String,
    #[serde(default)]
    arg: String,
    key: Option<String>,
    /// A phone passes its settings here. A desktop registers a host instead.
    settings: Option<Settings>,
}

fn execute(base: &str, request: &str, post: &Post) -> crate::Result<serde_json::Value> {
    let req: Request = serde_json::from_str(request).map_err(|_| crate::BAD)?;
    let (base, key) = (Path::new(base), req.key.as_deref());
    match &req.settings {
        None => run(base, &req.op, &req.arg, key, post),
        settings => run_with(base, &req.op, &req.arg, key, settings.as_ref(), post),
    }
}

/// # Safety
/// Both strings must remain valid, NUL-terminated UTF-8 for this call.
/// post must respect buffer bounds, never retain pointers or unwind.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cantrip_peer(
    base: *const c_char,
    request: *const c_char,
    post: Callback,
) -> *mut c_char {
    let reply = std::panic::catch_unwind(|| {
        if base.is_null() || request.is_null() {
            return Err(crate::BAD);
        }
        let base = unsafe { CStr::from_ptr(base) }
            .to_str()
            .map_err(|_| crate::BAD)?;
        let req = unsafe { CStr::from_ptr(request) }
            .to_str()
            .map_err(|_| crate::BAD)?;
        execute(base, req, &|token, data| {
            let Ok(token) = CString::new(token) else {
                return (0, vec![]);
            };
            let mut buf = vec![0; 900_000];
            let n = unsafe {
                post(
                    token.as_ptr(),
                    data.as_ptr(),
                    data.len(),
                    buf.as_mut_ptr(),
                    buf.len(),
                )
            };
            if n <= 0 || n as usize > buf.len() {
                return (
                    u16::try_from(n.saturating_neg()).unwrap_or_default(),
                    vec![],
                );
            }
            buf.truncate(n as usize);
            (200, buf)
        })
    })
    .unwrap_or(Err(crate::BAD))
    .unwrap_or_else(|e| json!({"error":e}));
    CString::new(reply.to_string())
        .expect("JSON escapes NUL")
        .into_raw()
}
/// # Safety
/// Pass only a live pointer returned by cantrip_peer, exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cantrip_peer_free(p: *mut c_char) {
    if !p.is_null() {
        drop(unsafe { CString::from_raw(p) })
    }
}
