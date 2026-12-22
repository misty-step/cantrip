//! Vocabulary, provider choices and preferences owned by the account.
//!
//! Every device holds the same document: one stamped value per key, where a
//! removal keeps its stamp. The latest change to a key wins, so any order of
//! merges on any device ends in the same place. Hosts pass what they have now
//! and get back what the account holds; they never see stamps.
use crate::{BAD, Login, Post, Result, State, crypto::*, now};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, sync::OnceLock};

/// Flat keys such as `vocab/overmind` or `pref/typing_wpm`. A `null` from a
/// host means it can't tell right now, which is never a removal. A `null`
/// from the account means someone removed it.
pub type Settings = Map<String, Value>;
pub(crate) type Document = BTreeMap<String, Entry>;
/// Sealed and encoded, this stays within the service's limit.
const LIMIT: usize = 190_000;
const LARGE: &str = "This vocabulary is too large to share. Your words stay on this device.";
const VOCABULARY: &str = "vocab/";
/// Which member is the sign-in key. Hosts ignore names they don't know.
pub(crate) const SIGN_IN: &str = "account/sign-in";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Entry {
    /// `null` after a removal.
    v: Value,
    /// Milliseconds, and always later than the change it replaced.
    t: u64,
}
impl Entry {
    fn wins(&self, other: &Self) -> bool {
        // A tie is broken by content so that every device agrees.
        (self.t, self.v.to_string()) > (other.t, other.v.to_string())
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Sealed {
    value: String,
    epoch: usize,
    version: u64,
}

/// The desktop's own settings, read before a sync and updated after it.
pub struct Host {
    /// `None` when they can't be read, which leaves the account untouched.
    pub read: fn() -> Option<Settings>,
    /// The account's settings, then what `read` returned.
    pub apply: fn(&Settings, &Settings),
}
static HOST: OnceLock<Host> = OnceLock::new();
pub fn set_host(host: Host) {
    let _ = HOST.set(host);
}
pub(crate) fn host() -> Option<&'static Host> {
    HOST.get()
}

fn merge(into: &mut Document, from: &Document) {
    for (key, entry) in from {
        if into.get(key).is_none_or(|held| entry.wins(held)) {
            into.insert(key.clone(), entry.clone());
        }
    }
}

/// The same word on two devices keeps the spellings heard on both.
fn joined(held: &Value, local: &Value) -> Value {
    let mut out = held.clone();
    if let (Some(all), Some(more)) = (
        out["sounds_like"].as_array_mut(),
        local["sounds_like"].as_array(),
    ) {
        for spelling in more {
            if !all.contains(spelling) {
                all.push(spelling.clone());
            }
        }
    }
    out
}

impl Login {
    pub(crate) fn setting(&self, key: &str) -> Option<&Value> {
        self.settings.get(key).map(|held| &held.v)
    }

    pub(crate) fn stamp(&mut self, key: &str, v: Value) {
        let after = self.settings.get(key).map_or(0, |held| held.t);
        let t = ((now() * 1000.) as u64).max(after.saturating_add(1));
        self.settings.insert(key.to_owned(), Entry { v, t });
    }

    /// Record what the person changed here since the last sync, before going
    /// online, so an offline edit keeps its own time.
    pub(crate) fn note_changes(&mut self, local: &Settings) {
        let Some(last) = self.host.take() else {
            return;
        };
        let mut next = local.clone();
        let keys: Vec<String> = last.keys().chain(local.keys()).cloned().collect();
        for key in keys {
            let (before, here) = (last.get(&key), local.get(&key));
            if here.is_some_and(Value::is_null) {
                match before {
                    Some(value) => next.insert(key, value.clone()),
                    None => next.remove(&key),
                };
                continue;
            }
            let here = here.cloned().unwrap_or(Value::Null);
            let held = self.settings.get(&key).map_or(&Value::Null, |e| &e.v);
            // An unchanged value is not an edit, and neither is a value this
            // device just received. A failed save changes nothing here, so
            // it can't look like a removal.
            if before.unwrap_or(&Value::Null) != &here && *held != here {
                self.stamp(&key, here);
            }
        }
        self.host = Some(next);
    }

    /// A device that just connected adds its own words. Where both have an
    /// answer, the account's stands.
    fn join(&mut self, local: &Settings) {
        for (key, here) in local.iter().filter(|(_, v)| !v.is_null()) {
            match self.settings.get(key).map(|held| held.v.clone()) {
                None => self.stamp(key, here.clone()),
                Some(held) if key.starts_with(VOCABULARY) && !held.is_null() => {
                    let both = joined(&held, here);
                    if both != held {
                        self.stamp(key, both);
                    }
                }
                Some(_) => {}
            }
        }
        let known = local.iter().filter(|(_, v)| !v.is_null());
        self.host = Some(known.map(|(k, v)| (k.clone(), v.clone())).collect());
    }

    fn opened(&self, sealed: Option<&Sealed>) -> Result<Document> {
        let Some(sealed) = sealed else {
            return Ok(Document::new());
        };
        let root = self.roots.get(sealed.epoch).ok_or(BAD)?;
        let clear = Seal(&self.id, root).decrypt("settings", &decode(&sealed.value)?)?;
        serde_json::from_slice(&clear).map_err(|_| BAD)
    }

    pub(crate) fn sync_settings(
        &mut self,
        post: &Post,
        state: &mut State,
        local: &Settings,
    ) -> Result<()> {
        self.publish(post, state, Some(local))
    }

    /// Merge and save the account's document. `local` is this device's own
    /// settings, needed once to join them.
    pub(crate) fn publish(
        &mut self,
        post: &Post,
        state: &mut State,
        local: Option<&Settings>,
    ) -> Result<()> {
        for _ in 0..5 {
            let theirs = self.opened(state.settings.as_ref())?;
            merge(&mut self.settings, &theirs);
            if let Some(local) = local.filter(|_| self.host.is_none()) {
                self.join(local);
            }
            // Seal again after a device is removed, even without an edit.
            let current = state.settings.as_ref().map(|s| s.epoch);
            if self.settings == theirs && current.is_none_or(|epoch| epoch == self.epoch()) {
                return Ok(());
            }
            let clear = serde_json::to_vec(&self.settings).map_err(|_| BAD)?;
            if clear.len() > LIMIT {
                return Err(LARGE);
            }
            let value = encode(self.seal()?.encrypt("settings", &clear)?);
            let version = state.settings.as_ref().map_or(0, |s| s.version);
            match self.call(post, "settings", json!({"value":value,"version":version})) {
                Err(crate::CHANGED) => *state = self.refresh(post)?.ok_or(BAD)?,
                Err(error) => return Err(error),
                Ok(_) => {
                    state.settings = Some(Sealed {
                        value,
                        epoch: self.epoch(),
                        version: version + 1,
                    });
                    return Ok(());
                }
            }
        }
        Err(crate::CHANGED)
    }

    /// What the account holds. A removed key is `null`, so a host only ever
    /// removes something a person removed.
    pub(crate) fn shared_settings(&self) -> Settings {
        let entries = self.settings.iter();
        entries.map(|(k, e)| (k.clone(), e.v.clone())).collect()
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
