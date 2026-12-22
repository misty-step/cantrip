use super::post;
use std::ffi::{CStr, c_char};

type Inbox = unsafe extern "C" fn(*const u8, usize);

type Post = unsafe extern "C" fn(*const c_char, *const u8, usize, *mut u8, usize) -> isize;
type SavedKey = unsafe extern "C" fn(i32, *mut u8, usize) -> usize;
unsafe extern "C" {
    fn cantrip_account(base: *const c_char, show: bool, post: Post, saved: SavedKey, inbox: Inbox);
}

unsafe extern "C" fn inbox(data: *const u8, len: usize) {
    let bytes = if data.is_null() {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(data, len) }
    };
    super::phone::publish(bytes);
}
pub(crate) fn start(show: bool) {
    super::settings::host();
    // Swift calls these symbols via the bridging header.
    std::hint::black_box(cantrip_account::cantrip_peer as *const ());
    std::hint::black_box(cantrip_account::cantrip_peer_free as *const ());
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
                inbox,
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
    if crate::cantrip::offline::forced() || size > 900_000 {
        return 0;
    }
    // The bridge lends live disjoint buffers for the duration of this call.
    let Ok(token) = unsafe { CStr::from_ptr(token) }.to_str() else {
        return 0;
    };
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return 0;
    }
    let (status, bytes) = post(token, unsafe { std::slice::from_raw_parts(data, size) });
    if status != 200 {
        return -(status as isize);
    }
    if bytes.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), output, bytes.len()) };
    bytes.len() as isize
}

// Called only by a confirmed single-provider share on this Mac.
unsafe extern "C" fn cantrip_vault_key(provider: i32, output: *mut u8, capacity: usize) -> usize {
    if crate::cantrip::offline::forced() {
        return 0;
    }
    let provider = match provider {
        1 => crate::cantrip::catalog::Provider::Gemini,
        2 => crate::cantrip::catalog::Provider::OpenRouter,
        _ => return 0,
    };
    // Never export environment variables, helpers or legacy account credentials.
    let Ok(Some(key)) = crate::cantrip::secrets::setup::stored(provider) else {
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
