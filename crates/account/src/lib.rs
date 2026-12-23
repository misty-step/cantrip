//! One peer protocol. Hosts supply a fixed-origin, non-redirecting transport;
//! the core owns keys, authentication, enrollment and the encrypted library.
mod crypto;
mod ffi;
mod library;
mod meetings;
mod settings;
mod signin;
mod vault;
use crypto::*;
pub use ffi::{cantrip_peer, cantrip_peer_free};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub use settings::{Host, Settings, set_host};
use std::{collections::BTreeMap, fs, path::Path};
type Result<T> = std::result::Result<T, &'static str>;
type Map = BTreeMap<String, String>;
const BAD: &str = "Could not verify encrypted account data.";
const CODE: &str = "Use your sign-in key or a current pairing code.";
const DENIED: &str = "Access denied. The invitation may have expired or this device was removed.";
const CHANGED: &str = "The device list or keys changed. Refresh and try again.";
const OFFLINE: &str = "Sync unavailable. Your local originals are safe.";
const UNLINKED: &str = "Create an account or join one first.";
const KEY: &str = "Save a Gemini or OpenRouter key on this device first.";
pub type Post<'a> = dyn Fn(&str, &[u8]) -> (u16, Vec<u8>) + 'a;
fn string(v: &Value) -> Result<&str> {
    v.as_str().ok_or(BAD)
}
#[expect(
    clippy::disallowed_methods,
    reason = "clock boundary for this standalone static library"
)]
fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

#[derive(Deserialize, Serialize)]
struct Pair {
    seed: Key,
    inviter: String,
}
impl Pair {
    fn parse(code: &str) -> Result<(String, Self)> {
        let parts = code.split('.').collect::<Vec<_>>();
        let ["CANTRIP2", id, seed, inviter] = parts.as_slice() else {
            return Err(CODE);
        };
        parse(id).and_then(|_| parse(inviter)).map_err(|_| CODE)?;
        Ok((
            id.to_string(),
            Self {
                seed: decode(seed)
                    .map_err(|_| CODE)?
                    .try_into()
                    .map_err(|_| CODE)?,
                inviter: inviter.to_string(),
            },
        ))
    }
    fn challenge(&self, id: &str) -> String {
        hex::encode(Seal(id, &self.seed).key("claim"))
    }
    fn fingerprint(&self, id: &str, device: &str, public: &str) -> String {
        Seal(id, &self.seed).tag(format!("approve/{}/{device}/{public}", self.inviter).as_bytes())
            [..12]
            .to_ascii_uppercase()
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    id: String,
    public_key: Option<String>,
    proof: Option<String>,
}
/// What an account could hold before the service reported a limit.
fn limit() -> u64 {
    1_000_000_000
}
#[derive(Deserialize, Serialize)]
struct State {
    #[serde(default)]
    legacy: bool,
    devices: Vec<Device>,
    epoch: usize,
    envelope: String,
    credentials: Map,
    waiting: Option<Device>,
    pending: bool,
    used: u64,
    #[serde(default = "limit")]
    limit: u64,
    settings: Option<settings::Sealed>,
}
#[derive(Deserialize, Serialize)]
struct Login {
    id: String,
    token: String,
    private: Key,
    roots: Vec<Key>,
    joining: Option<Pair>,
    inviting: Option<Pair>,
    creating: Option<String>,
    migrating: bool,
    since: Option<f64>,
    credentials: Map,
    devices: Vec<String>,
    used: u64,
    #[serde(default = "limit")]
    limit: u64,
    #[serde(default)]
    settings: settings::Document,
    /// This device's own settings at its last sync, to tell its edits apart.
    #[serde(default)]
    host: Option<Settings>,
}
/// A repeatable name for comparing two screens, not an authorization token.
/// No device inventory, host names or user-supplied names go to the server.
pub fn device_label(id: &str) -> String {
    const NAMES: [&str; 16] = [
        "Alder", "Birch", "Cedar", "Elm", "Fir", "Hazel", "Ivy", "Juniper", "Laurel", "Maple",
        "Oak", "Pine", "Rowan", "Spruce", "Willow", "Yew",
    ];
    let tag = u32::from_str_radix(&hash(id)[..8], 16).expect("hex digest");
    format!("{} · {:06}", NAMES[(tag >> 28) as usize], tag % 1_000_000)
}

impl Login {
    fn new(id: String) -> Result<Self> {
        parse(&id)?;
        Ok(Self {
            id,
            token: hex::encode(random()?),
            private: random()?,
            roots: vec![],
            joining: None,
            inviting: None,
            creating: None,
            migrating: false,
            since: None,
            credentials: Map::new(),
            devices: vec![],
            used: 0,
            limit: limit(),
            settings: Default::default(),
            host: None,
        })
    }
    fn device(&self) -> String {
        hash(&self.token)
    }
    fn epoch(&self) -> usize {
        self.roots.len().saturating_sub(1)
    }
    fn seal(&self) -> Result<Seal<'_>> {
        Ok(Seal(&self.id, self.roots.last().ok_or(BAD)?))
    }
    fn call(&self, post: &Post, op: &str, mut req: Value) -> Result<Value> {
        req["id"] = json!(self.id);
        req["op"] = json!(op);
        req["epoch"] = json!(self.epoch());
        let token = match op {
            "create" => self.creating.clone().ok_or(CODE)?,
            "join" => self.joining.as_ref().ok_or(CODE)?.challenge(&self.id),
            _ => self.token.clone(),
        };
        let bytes = serde_json::to_vec(&req).map_err(|_| BAD)?;
        if bytes.len() > 900000 {
            return Err("This update is too large.");
        }
        let (status, response) = post(&token, &bytes);
        match status {
            200 if response.len() <= 900000 => serde_json::from_slice(&response).map_err(|_| BAD),
            202 if op == "state" && self.joining.is_some() => Ok(Value::Null),
            403 => Err(DENIED),
            409 => Err(CHANGED),
            507 => Err("Account storage is full. Originals remain on this device."),
            _ => Err(OFFLINE),
        }
    }
    fn grant(&self, device: &str, public: &str) -> Result<Value> {
        Ok(
            json!({"tokenHash":device,"publicKey":public,"proof":self.proof(device,public)?,"envelope":self.wrap(device,public)?}),
        )
    }
    fn slot(&self, legacy: bool, name: &str) -> Result<String> {
        if legacy {
            return Ok(name.to_string());
        }
        let seed = Seal(&self.id, self.roots.first().ok_or(BAD)?).key("slots");
        Ok(Seal(&self.id, &seed).tag(name.as_bytes()))
    }
    fn refresh(&mut self, post: &Post) -> Result<Option<State>> {
        let raw = self.call(post, "state", json!({}))?;
        if raw.is_null() {
            return Ok(None);
        }
        let s: State = serde_json::from_value(raw).map_err(|_| BAD)?;
        self.unwrap(s.epoch, &s.envelope)?;
        let mut found = false;
        for d in &s.devices {
            parse(&d.id)?;
            if let Some(pk) = &d.public_key {
                if d.proof.as_deref() != Some(&self.proof(&d.id, pk)?) {
                    return Err(BAD);
                }
                if d.id == self.device() {
                    found = pk == &self.public()
                }
            }
        }
        if !found {
            return Err(BAD);
        }
        let mut keys = Map::new();
        for name in ["Gemini", "OpenRouter"] {
            let Some(value) = s.credentials.get(&self.slot(s.legacy, name)?) else {
                continue;
            };
            let clear = self
                .seal()?
                .decrypt(&format!("key/{name}"), &decode(value)?)?;
            keys.insert(name.to_string(), String::from_utf8(clear).map_err(|_| BAD)?);
        }
        if keys.len() != s.credentials.len() {
            return Err(BAD);
        }
        self.credentials = keys;
        self.used = s.used;
        self.limit = s.limit;
        self.devices = s.devices.iter().map(|d| d.id.clone()).collect();
        self.joining = None;
        self.migrating = false;
        self.creating = None;
        if !s.pending {
            self.inviting = None;
        }
        Ok(Some(s))
    }
    fn rotate(&mut self, post: &Post, state: &State, target: &str) -> Result<()> {
        if !self.devices.iter().any(|d| d == target) || self.devices.len() < 2 {
            return Err("Choose another enrolled device.");
        }
        self.roots.push(random()?);
        let mut wraps = json!({});
        for d in &state.devices {
            if d.id != target {
                let pk = d
                    .public_key
                    .as_ref()
                    .ok_or("Update or remove the older device first.")?;
                wraps[&d.id] =
                    json!({"proof":self.proof(&d.id,pk)?,"envelope":self.wrap(&d.id,pk)?});
            }
        }
        let mut credentials = Map::new();
        for (name, key) in &self.credentials {
            credentials.insert(
                self.slot(state.legacy, name)?,
                encode(
                    self.seal()?
                        .encrypt(&format!("key/{name}"), key.as_bytes())?,
                ),
            );
        }
        // Compare-and-swap against the epoch and ciphertexts we actually read.
        self.roots.pop();
        self.call(post,"revoke",json!({"name":target,"wraps":wraps,"credentials":credentials,"previousCredentials":state.credentials}))?;
        Ok(())
    }
    fn view(&self, dir: &Path, state: Option<&State>) -> Result<Value> {
        let labels: Map = self
            .devices
            .iter()
            .map(|id| (id.clone(), device_label(id)))
            .collect();
        let signin = self.signin();
        let mut view = json!({
          "enrolled": self.joining.is_none() && !self.migrating && self.creating.is_none(),
          "joining": self.joining.is_some(), "device": self.device(),
          "devices": self.devices, "labels":labels, "signin":signin,
          "keys": self.credentials.keys().collect::<Vec<_>>(), "credentials": self.credentials,
          "used": self.used, "limit": self.limit, "send": match self.since {None=>"off",Some(0.)=>"all",_=>"new"},
          "notes": self.notes(dir)?, "settings": self.shared_settings()
        });
        if let Some(pair) = &self.joining {
            view["fingerprint"] = json!(pair.fingerprint(&self.id, &self.device(), &self.public()));
        }
        if let Some(pair) = &self.inviting {
            view["code"] = json!(format!(
                "CANTRIP2.{}.{}.{}",
                self.id,
                encode(pair.seed),
                pair.inviter
            ));
            if let Some(d) = state.and_then(|s| s.waiting.as_ref()) {
                view["fingerprint"] =
                    json!(pair.fingerprint(&self.id, &d.id, d.public_key.as_ref().ok_or(BAD)?));
            }
        }
        Ok(view)
    }
}
fn empty() -> Value {
    json!({"enrolled":false,"joining":false,"device":"","devices":[],"labels":{},"keys":[],"send":"off","notes":[],"credentials":{},"used":0,"limit":limit(),"settings":{}})
}

/// Does not contact the service or initiate enrollment.
pub fn shared_key(base: &Path, provider: &str) -> Option<String> {
    vault::read(&base.join("Account"))
        .ok()??
        .credentials
        .remove(provider)
}
/// A desktop's settings follow each sync. Nothing changes when it is offline,
/// signed out or can't read them.
pub fn run(base: &Path, op: &str, arg: &str, key: Option<&str>, post: &Post) -> Result<Value> {
    let Some(host) = settings::host().filter(|_| op == "sync") else {
        return run_with(base, op, arg, key, None, post);
    };
    let local = (host.read)();
    let result = run_with(base, op, arg, key, local.as_ref(), post);
    // One oversized recording must not hold back the words.
    let held = match &result {
        Ok(view) => Some(view["settings"].clone()),
        Err(_) => run_with(base, "local", "", None, None, post)
            .ok()
            .map(|mut view| view["settings"].take()),
    };
    if let (Some(local), Some(Value::Object(shared))) = (&local, held) {
        (host.apply)(&shared, local);
        // Remember what was saved, so the next change here reads as an edit.
        let saved = (host.read)();
        let _ = run_with(base, "note", "", None, saved.as_ref(), post);
    }
    result
}
/// `sync` takes this device's settings and returns the account's. `note` then
/// records what the device saved, without going online.
pub fn run_with(
    base: &Path,
    op: &str,
    arg: &str,
    key: Option<&str>,
    settings: Option<&Settings>,
    post: &Post,
) -> Result<Value> {
    let dir = base.join("Account");
    if !dir.exists() && matches!(op, "local" | "status" | "sync" | "note" | "unsent") {
        return Ok(empty());
    }
    // Works while a sync is running, and offline.
    if op == "forget" {
        return library::forget(base, arg).map(|()| empty());
    }
    vault::prepare(&dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))
        .map_err(|_| vault::STORAGE)?;
    lock.try_lock()
        .map_err(|_| "Another sync is running. Please try again.")?;
    if op == "leave" {
        vault::clear(&dir)?;
        return Ok(empty());
    }
    let mut login = vault::read(&dir)?;
    if op == "cancel" && login.as_ref().is_some_and(|l| l.joining.is_some()) {
        vault::clear(&dir)?;
        return Ok(empty());
    }
    if login.is_none() {
        login = vault::legacy(&dir)?
    }
    let arg = arg.trim();
    let mut l = match login {
        None if op == "create" => {
            let invite = if !arg.is_empty() {
                arg.to_string()
            } else if dir.join("invite").exists() {
                fs::read_to_string(dir.join("invite"))
                    .map_err(|_| CODE)?
                    .trim()
                    .to_owned()
            } else {
                hex::encode(random()?)
            };
            parse(&invite).map_err(|_| "Check your private invitation.")?;
            let mut l = Login::new(hash(&invite))?;
            l.roots.push(random()?);
            l.creating = Some(invite);
            l
        }
        None if op == "pair" && arg.starts_with(signin::PREFIX) => {
            let (l, state) = signin::sign_in(post, arg)?;
            vault::save(&dir, &l)?;
            return l.view(&dir, Some(&state));
        }
        None if op == "pair" && !arg.is_empty() => {
            let (id, pair) = Pair::parse(arg)?;
            let mut l = Login::new(id)?;
            l.joining = Some(pair);
            l.call(
                post,
                "join",
                json!({"tokenHash":l.device(),"publicKey":l.public()}),
            )?;
            vault::save(&dir, &l)?;
            return l.view(&dir, None);
        }
        None if matches!(op, "local" | "status" | "sync" | "note" | "unsent") => return Ok(empty()),
        None => return Err(UNLINKED),
        Some(l) if op == "local" => return l.view(&dir, None),
        Some(l) if op == "unsent" => {
            let mut view = l.view(&dir, None)?;
            view["unsent"] = json!(l.unsent(base, &dir)?);
            return Ok(view);
        }
        Some(l) if op == "create" && l.creating.is_none() || op == "pair" && !arg.is_empty() => {
            return Err("Leave this account before joining another.");
        }
        Some(l) => l,
    };
    let settings = settings.filter(|_| matches!(op, "sync" | "note"));
    if let Some(local) = settings.filter(|_| l.host.is_some()) {
        let before = (l.settings.clone(), l.host.clone());
        l.note_changes(local);
        if (&l.settings, &l.host) != (&before.0, &before.1) {
            vault::save(&dir, &l)?;
        }
    }
    if op == "note" {
        return l.view(&dir, None);
    }
    if l.creating.is_some() || l.migrating {
        // Persist first so a lost response never strands the only token.
        vault::save(&dir, &l)?;
        let op = if l.migrating { "migrate" } else { "create" };
        if let Err(e) = l.call(post, op, l.grant(&l.device(), &l.public())?)
            && e != DENIED
        {
            return Err(e);
        }
    }
    let mut state = match l.refresh(post) {
        Ok(Some(state)) => state,
        Ok(None) => return l.view(&dir, None),
        Err(DENIED) if l.migrating => return Err(DENIED),
        Err(DENIED) => {
            vault::clear(&dir)?;
            return Err(DENIED);
        }
        Err(e) => return Err(e),
    };
    vault::save(&dir, &l)?;
    vault::retire_legacy(&dir)?;
    let (mut path, mut secret, mut more) = (None, None, false);
    match op {
        "status" | "create" => {}
        "key" => secret = Some(l.create_signin(post, &mut state)?),
        "pair" => {
            let pair = Pair {
                seed: random()?,
                inviter: l.public(),
            };
            l.call(
                post,
                "pair",
                json!({"tokenHash":hash(&pair.challenge(&l.id))}),
            )?;
            l.inviting = Some(pair);
        }
        "cancel" => {
            l.call(post, "cancel", json!({}))?;
            l.inviting = None;
        }
        "approve" => {
            let pair = l.inviting.as_ref().ok_or(CODE)?;
            let d = state.waiting.as_ref().ok_or(CODE)?;
            let pk = d.public_key.as_ref().ok_or(BAD)?;
            if !pair.fingerprint(&l.id, &d.id, pk).eq_ignore_ascii_case(arg) {
                return Err("Fingerprint mismatch. Do not approve.");
            }
            l.call(post, "approve", l.grant(&d.id, pk)?)?;
            l.inviting = None;
        }
        "share" | "unshare" => {
            if !matches!(arg, "Gemini" | "OpenRouter") {
                return Err(KEY);
            }
            let value = if op == "share" {
                let key = key
                    .filter(|k| !k.trim().is_empty() && k.len() <= 4096)
                    .ok_or(KEY)?;
                Some(encode(
                    l.seal()?.encrypt(&format!("key/{arg}"), key.as_bytes())?,
                ))
            } else {
                None
            };
            l.call(
                post,
                "share",
                json!({"name":l.slot(state.legacy,arg)?,"value":value}),
            )?;
        }
        "revoke" => {
            l.rotate(post, &state, arg)?;
            if arg == l.device() {
                vault::clear(&dir)?;
                return Ok(empty());
            }
        }
        "destroy" => {
            l.call(post, "destroy", json!({}))?;
            vault::clear(&dir)?;
            return Ok(empty());
        }
        "send" => {
            l.since = match arg {
                "all" => Some(0.),
                "new" => Some(now()),
                "off" => None,
                _ => return Err("Choose all, new or off."),
            };
        }
        "sync" => {
            // Recordings keep moving even if the settings can't.
            let shared = settings.map_or(Ok(()), |s| l.sync_settings(post, &mut state, s));
            vault::save(&dir, &l)?;
            more = l.sync(post, base, &dir)?;
            shared?
        }
        "audio" => path = Some(l.download(post, &dir, arg)?),
        _ => return Err("Unknown account command."),
    }
    if matches!(op, "revoke" | "share" | "unshare" | "approve" | "key") {
        state = l.refresh(post)?.ok_or(BAD)?;
    }
    if !matches!(op, "sync" | "status" | "create" | "audio") {
        vault::save(&dir, &l)?;
    }
    let mut view = l.view(&dir, Some(&state))?;
    if more {
        view["more"] = json!(true)
    }
    if let Some(p) = path {
        view["path"] = json!(p)
    }
    if let Some(key) = secret {
        view["key"] = json!(key)
    }
    Ok(view)
}

#[cfg(test)]
mod tests;
