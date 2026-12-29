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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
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
                || self
                    .summary
                    .as_ref()
                    .is_some_and(|s| s.to_lowercase().contains(term))
                || self
                    .source
                    .as_deref()
                    .is_some_and(|s| s.to_lowercase().contains(term))
                || self
                    .versions
                    .iter()
                    .any(|v| v.text.to_lowercase().contains(term))
        })
    }
    #[cfg(all(target_os = "macos", hex_capture))]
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

/// Swap the entire view atomically, including on account revocation.
// Windows has no account host to publish notes.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn publish(data: &[u8]) {
    let next = decode(data).unwrap_or_default();
    let mut notes = INBOX.write().unwrap_or_else(|e| e.into_inner());
    if notes.iter().map(|n| n.key).eq(next.iter().map(|n| n.key)) {
        return;
    }
    *notes = next.into();
    drop(notes);
    #[cfg(all(target_os = "macos", hex_capture))]
    crate::paste::browse::phone_changed();
}

pub(crate) fn demo() -> Arc<[Note]> {
    let data = serde_json::json!([{
        "id": "b".repeat(64), "timestamp": crate::history::now_ms() - 30000,
        "source": "iPhone", "title": "The lighthouse on Sunday", "versions": [
            {"label":"Raw", "text":"So, um, let’s meet at the lighthouse on Sunday."},
            {"label":"Clean", "text":"Let’s meet at the lighthouse on Sunday."}
        ]
    }]);
    decode(&serde_json::to_vec(&data).unwrap()).unwrap().into()
}
