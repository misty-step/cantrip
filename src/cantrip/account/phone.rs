//! The authenticated inbox is a transient view. Never insert its contents into
//! retained History, the automatic paste target, the CLI or the local archive.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Arc, LazyLock, RwLock};

pub(crate) type Key = [u8; 32];

#[derive(Deserialize, Serialize)]
pub(crate) struct Version {
    pub label: String,
    pub text: String,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Note {
    #[serde(skip)]
    pub key: Key,
    pub id: String,
    pub title: String,
    pub timestamp: u64,
    pub versions: Vec<Version>,
}

impl Note {
    pub(crate) fn matches(&self, terms: &[String]) -> bool {
        if terms.is_empty() {
            return true;
        }
        let title = self.title.to_lowercase();
        terms.iter().all(|term| {
            title.contains(term)
                || "iphone".contains(term)
                || self
                    .versions
                    .iter()
                    .any(|v| v.text.to_lowercase().contains(term))
        })
    }
    pub(crate) fn raw(&self) -> Option<&str> {
        self.versions
            .first()
            .map(|v| v.text.as_str())
            .filter(|s| !s.trim().is_empty())
    }
}

static INBOX: LazyLock<RwLock<Arc<[Note]>>> = LazyLock::new(RwLock::default);

pub(crate) fn snapshot() -> Arc<[Note]> {
    INBOX.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn resolve(key: Key, version: usize) -> Option<String> {
    let notes = snapshot();
    let value = notes.iter().find(|n| n.key == key)?.versions.get(version)?;
    (!value.text.trim().is_empty()).then(|| value.text.clone())
}

fn decode(data: &[u8]) -> Option<Vec<Note>> {
    let mut notes: Vec<Note> = serde_json::from_slice(data).ok()?;
    for note in &mut notes {
        if note.id.len() != 64 || !note.id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        // Include the exact versions in the receipt. A new edit cannot silently
        // replace a selection made while the picker was open.
        note.key = Sha256::digest(serde_json::to_vec(&note).ok()?).into();
    }
    Some(notes)
}

/// Swift lends a JSON array only for this synchronous call. Empty or invalid
/// input clears the projection, including on account revocation.
pub(crate) unsafe extern "C" fn replace(data: *const u8, len: usize) {
    let next = if len == 0 || data.is_null() {
        None
    } else {
        decode(unsafe { std::slice::from_raw_parts(data, len) })
    };
    *INBOX.write().unwrap_or_else(|e| e.into_inner()) = next.unwrap_or_default().into();
    #[cfg(hex_capture)]
    crate::paste::browse::phone_changed();
}

pub(crate) fn demo() -> Arc<[Note]> {
    let data = serde_json::json!([{
        "id": "b".repeat(64), "timestamp": crate::history::now_ms() - 30000,
        "title": "The lighthouse on Sunday", "versions": [
            {"label":"Raw", "text":"So, um, let’s meet at the lighthouse on Sunday."},
            {"label":"Clean", "text":"Let’s meet at the lighthouse on Sunday."}
        ]
    }]);
    decode(&serde_json::to_vec(&data).unwrap()).unwrap().into()
}
