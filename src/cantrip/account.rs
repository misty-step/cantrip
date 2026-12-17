//! Narrow ABI for the shared Apple account client. No arbitrary destination,
//! redirect, shell, trace payload or inference capability.
use std::ffi::{CStr, c_char};
use std::time::Duration;

pub(crate) mod phone;
type Inbox = unsafe extern "C" fn(*const u8, usize);

const ENDPOINT: &str = "https://cantrip-sync.mistystep.io/v1";
type Post = unsafe extern "C" fn(*const c_char, *const u8, usize, *mut u8, usize) -> isize;
type SavedKey = unsafe extern "C" fn(i32, *mut u8, usize) -> usize;
unsafe extern "C" {
    fn cantrip_account(base: *const c_char, show: bool, post: Post, saved: SavedKey, inbox: Inbox);
}

pub(crate) fn start(show: bool) {
    if let Ok(base) = crate::app_paths::support_dir()
        && let Ok(path) = std::ffi::CString::new(base.as_os_str().as_encoded_bytes())
    {
        // Swift copies the string synchronously before scheduling the UI.
        unsafe {
            cantrip_account(
                path.as_ptr(),
                show,
                cantrip_vault_post,
                cantrip_vault_key,
                phone::replace,
            )
        };
    }
}

unsafe extern "C" fn cantrip_vault_post(
    token: *const c_char,
    data: *const u8,
    size: usize,
    output: *mut u8,
    capacity: usize,
) -> isize {
    if super::offline::forced() || size > 900_000 {
        return 0;
    }
    // The bridge lends live disjoint buffers for the duration of this call.
    let Ok(token) = unsafe { CStr::from_ptr(token) }.to_str() else {
        return 0;
    };
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return 0;
    }
    let agent = crate::net::agent(ENDPOINT, |cfg| {
        cfg.max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(45)))
    });
    let Ok(mut reply) = agent
        .post(ENDPOINT)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(unsafe { std::slice::from_raw_parts(data, size) })
    else {
        return 0;
    };
    if reply.status().as_u16() != 200 {
        return -isize::try_from(reply.status().as_u16()).unwrap_or_default();
    }
    let Ok(bytes) = reply
        .body_mut()
        .with_config()
        .limit(capacity as u64)
        .read_to_vec()
    else {
        return 0;
    };
    if bytes.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), output, bytes.len()) };
    bytes.len() as isize
}

// Called only by a confirmed single-provider share on the owner's Mac.
unsafe extern "C" fn cantrip_vault_key(provider: i32, output: *mut u8, capacity: usize) -> usize {
    if super::offline::forced() {
        return 0;
    }
    let provider = match provider {
        1 => super::catalog::Provider::Gemini,
        2 => super::catalog::Provider::OpenRouter,
        _ => return 0,
    };
    // Never export environment variables, helpers or legacy account credentials.
    let Ok(Some(key)) = super::secrets::setup::stored(provider) else {
        return 0;
    };
    if key.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(key.as_ptr(), output, key.len()) };
    key.len()
}

pub(crate) fn open_note(id: &str) {
    unsafe extern "C" {
        fn cantrip_open_note(id: *const c_char);
    }
    if let Ok(value) = std::ffi::CString::new(id) {
        unsafe { cantrip_open_note(value.as_ptr()) }
    }
}
