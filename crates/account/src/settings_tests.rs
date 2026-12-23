//! Linux, Mac and iPhone peers against one small in-memory service. The
//! service rules are the worker's, tested in sync/api.test.mjs.
use crate::{Settings, run_with};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap, path::Path};

#[path = "meeting_tests.rs"]
mod meetings;

type Rows = BTreeMap<String, Value>;
#[derive(Default)]
struct Service {
    epoch: u64,
    devices: Rows,
    pair: Option<(String, Value)>,
    credentials: Rows,
    settings: Option<Value>,
    notes: BTreeMap<(String, String), Value>,
    audio: BTreeMap<(String, String), Value>,
    offline: bool,
    /// The connection drops at this request, before or after it arrives.
    drops: Option<(usize, bool)>,
    /// None is a service from before it reported one.
    limit: Option<u64>,
    /// Runs once, just before the next settings write is judged.
    rival: Option<Value>,
    writes: usize,
    seen: String,
}
impl Service {
    fn handle(&mut self, token: &str, request: &[u8]) -> (u16, Vec<u8>) {
        if self.offline {
            return (0, vec![]);
        }
        let dropped = self.drops.map(|(left, arrives)| (left == 0, arrives));
        self.drops = self
            .drops
            .map(|(left, arrives)| (left.saturating_sub(1), arrives));
        if dropped == Some((true, false)) {
            return (0, vec![]);
        }
        self.seen.push_str(&String::from_utf8_lossy(request));
        let (status, reply) = self.answer(
            &crate::crypto::hash(token),
            &serde_json::from_slice(request).unwrap(),
        );
        if dropped == Some((true, true)) {
            return (0, vec![]);
        }
        (status, reply.to_string().into_bytes())
    }
    fn register(&mut self, r: &Value) {
        self.devices
            .insert(r["tokenHash"].as_str().unwrap().into(), r.clone());
    }
    fn answer(&mut self, me: &str, r: &Value) -> (u16, Value) {
        let op = r["op"].as_str().unwrap();
        let name = r["name"].as_str().unwrap_or_default().to_owned();
        match op {
            "create" => {
                self.register(r);
                return (200, json!({}));
            }
            "join" => {
                let Some((challenge, waiting)) = &mut self.pair else {
                    return (403, json!({}));
                };
                if challenge != me {
                    return (403, json!({}));
                }
                *waiting = json!({"id":r["tokenHash"],"publicKey":r["publicKey"]});
                return (200, json!({}));
            }
            _ => {}
        }
        if !self.devices.contains_key(me) {
            let waiting = self.pair.as_ref().is_some_and(|(_, w)| w["id"] == *me);
            return (if waiting { 202 } else { 403 }, json!({}));
        }
        if !matches!(op, "state" | "list" | "get" | "audio") && r["epoch"] != self.epoch {
            return (409, json!({}));
        }
        let mut reply = json!({});
        match op {
            "state" => {
                let devices: Vec<_> = self
                    .devices
                    .iter()
                    .map(|(id, d)| json!({"id":id,"publicKey":d["publicKey"],"proof":d["proof"]}))
                    .collect();
                reply = json!({"epoch":self.epoch,"legacy":false,"devices":devices,"used":0,
                    "credentials":self.credentials,"envelope":self.devices[me]["envelope"],
                    "pending":self.pair.is_some()});
                if let Some((_, w)) = &self.pair
                    && !w.is_null()
                {
                    reply["waiting"] = w.clone();
                }
                if let Some(settings) = &self.settings {
                    reply["settings"] = settings.clone();
                }
                if let Some(limit) = self.limit {
                    reply["limit"] = json!(limit);
                }
            }
            "pair" => {
                self.pair = Some((r["tokenHash"].as_str().unwrap().into(), Value::Null));
            }
            "approve" => {
                self.register(r);
                self.pair = None;
            }
            "share" => {
                self.credentials.remove(&name);
                if !r["value"].is_null() {
                    self.credentials.insert(name, r["value"].clone());
                }
            }
            "revoke" => {
                self.devices.remove(&name);
                for (id, wrap) in r["wraps"].as_object().unwrap() {
                    self.devices.get_mut(id).unwrap()["envelope"] = wrap["envelope"].clone();
                    self.devices.get_mut(id).unwrap()["proof"] = wrap["proof"].clone();
                }
                self.credentials = serde_json::from_value(r["credentials"].clone()).unwrap();
                self.epoch += 1;
            }
            "settings" => {
                if let Some(rival) = self.rival.take() {
                    self.settings = Some(rival);
                }
                let version = self
                    .settings
                    .as_ref()
                    .map_or(0, |s| s["version"].as_u64().unwrap());
                if r["version"] != version {
                    return (409, json!({}));
                }
                self.writes += 1;
                self.settings =
                    Some(json!({"value":r["value"],"epoch":self.epoch,"version":version+1}));
            }
            "reserve" => {}
            "chunk" => {
                self.audio.insert(
                    (me.into(), name),
                    json!({"value":r["value"],"epoch":self.epoch}),
                );
            }
            "put" => {
                self.notes.insert(
                    (me.into(), name),
                    json!({"value":r["value"],"epoch":self.epoch,"version":r["version"]}),
                );
            }
            "remove" => {
                self.notes.remove(&(me.into(), name));
                for tag in r["audio"].as_array().unwrap() {
                    let tag = tag.as_str().unwrap().to_owned();
                    self.audio.remove(&(me.into(), tag));
                }
            }
            "list" => {
                let records: Vec<_> = self
                    .notes
                    .iter()
                    .filter(|((source, _), _)| source != me)
                    .map(|((source, name), n)| {
                        json!({"source":source,"name":name,"version":n["version"],"epoch":n["epoch"]})
                    })
                    .collect();
                reply = json!({"records":records});
            }
            "get" | "audio" => {
                let rows = if op == "get" {
                    &self.notes
                } else {
                    &self.audio
                };
                let Some(row) = rows.get(&(r["source"].as_str().unwrap().into(), name)) else {
                    return (404, json!({}));
                };
                reply = row.clone();
            }
            _ => panic!("{op}"),
        }
        (200, reply)
    }
}

/// One device: its private folder and the settings its own app holds.
struct Peer<'a> {
    dir: tempfile::TempDir,
    service: &'a RefCell<Service>,
    local: Settings,
}
impl<'a> Peer<'a> {
    fn new(service: &'a RefCell<Service>) -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            service,
            local: Settings::new(),
        }
    }
    fn call(&self, op: &str, arg: &str, key: Option<&str>) -> crate::Result<Value> {
        let post = |token: &str, data: &[u8]| self.service.borrow_mut().handle(token, data);
        let settings = matches!(op, "sync" | "note").then_some(&self.local);
        run_with(self.dir.path(), op, arg, key, settings, &post)
    }
    fn act(&self, op: &str, arg: &str) -> Value {
        self.call(op, arg, None).unwrap()
    }
    /// A sync whose result the app couldn't save.
    fn receive_only(&self) -> Value {
        self.act("sync", "")
    }
    fn sync(&mut self) {
        let view = self.act("sync", "");
        for (key, value) in view["settings"].as_object().unwrap() {
            if value.is_null() {
                self.local.remove(key);
            } else {
                self.local.insert(key.clone(), value.clone());
            }
        }
        self.act("note", "");
    }
    fn say(&mut self, term: &str, sounds_like: &[&str]) {
        self.local.insert(
            format!("vocab/{}", term.to_lowercase()),
            json!({"term":term,"sounds_like":sounds_like}),
        );
    }
    fn invite(&self, other: &mut Self) {
        let code = self.act("pair", "")["code"].as_str().unwrap().to_owned();
        other.act("pair", &code);
        let proof = self.act("status", "")["fingerprint"].clone();
        self.act("approve", proof.as_str().unwrap());
        other.sync();
    }
}
fn trio(service: &RefCell<Service>) -> [Peer<'_>; 3] {
    let [linux, mut mac, mut phone] = [(); 3].map(|()| Peer::new(service));
    linux.act("create", "");
    linux.invite(&mut mac);
    mac.invite(&mut phone);
    [linux, mac, phone]
}
fn record(root: &Path, words: &str) {
    let take = root.join("archive/1697445513059-1-0");
    std::fs::create_dir_all(&take).unwrap();
    let mut wav = b"RIFF\0\0\0\0WAVE".to_vec();
    wav.resize(64_044, 7);
    std::fs::write(take.join("audio.wav"), wav).unwrap();
    std::fs::write(take.join("raw.txt"), words).unwrap();
    std::fs::write(take.join("captured"), "").unwrap();
}

#[test]
fn linux_mac_and_iphone_own_keys_settings_words_and_recordings_equally() {
    let service = RefCell::default();
    let mut peers = trio(&service);
    let studio = [
        ("Supercortex", "super cortex"),
        ("Overmind", "over mind"),
        ("Manaburn", "mana burn"),
        ("Misty Step", "misty stepp"),
    ];
    for (at, (term, heard)) in studio.iter().enumerate() {
        let who = at % 3;
        peers[who].say(term, &[heard]);
        peers[who]
            .local
            .insert("pref/typing_wpm".into(), json!(60 + at));
        peers[who].local.insert(
            "config/transcription.model".into(),
            json!(format!("model-{at}")),
        );
        let secret = format!("synthetic-key-{at}");
        peers[who].call("share", "Gemini", Some(&secret)).unwrap();
        peers[who].sync();
        for peer in &mut peers {
            peer.sync();
            assert_eq!(peer.act("status", "")["credentials"]["Gemini"], secret);
            assert_eq!(peer.local["pref/typing_wpm"], 60 + at);
            assert_eq!(
                peer.local["config/transcription.model"],
                format!("model-{at}")
            );
            for (term, heard) in &studio[..=at] {
                let entry = &peer.local[&format!("vocab/{}", term.to_lowercase())];
                assert_eq!(*entry, json!({"term":term,"sounds_like":[heard]}));
            }
        }
    }
    assert_eq!(peers[0].local, peers[1].local);
    assert_eq!(peers[1].local, peers[2].local);

    for (at, peer) in peers.iter().enumerate() {
        record(peer.dir.path(), &format!("Overmind note {at}"));
        peer.act("send", "all");
        peer.act("sync", "");
    }
    for (at, peer) in peers.iter().enumerate() {
        let notes = peer.act("sync", "")["notes"].clone();
        let words = notes.to_string();
        assert_eq!(notes.as_array().unwrap().len(), 2);
        for other in 0..3 {
            assert_eq!(words.contains(&format!("note {other}")), other != at);
        }
        let id = notes[0]["id"].as_str().unwrap();
        let path = peer.act("audio", id)["path"].as_str().unwrap().to_owned();
        assert_eq!(std::fs::metadata(path).unwrap().len(), 64_044);
        // A received note is never sent again as this device's own.
        let sent = service.borrow().notes.len();
        peer.act("sync", "");
        assert_eq!(service.borrow().notes.len(), sent);
    }
    // The service saw no words, keys or setting names.
    let seen = &service.borrow().seen;
    for private in [
        "Overmind",
        "overmind",
        "synthetic-key",
        "typing_wpm",
        "model-",
    ] {
        assert!(!seen.contains(private), "{private}");
    }
}

#[test]
fn a_joining_device_adds_its_words_and_takes_the_accounts_choices() {
    let service = RefCell::default();
    let mut linux = Peer::new(&service);
    linux.act("create", "");
    linux.say("Overmind", &["over mind"]);
    linux.local.insert("pref/typing_wpm".into(), json!(80));
    linux.sync();
    let mut mac = Peer::new(&service);
    mac.say("Overmind", &["overmined"]);
    mac.say("Manaburn", &["mana burn"]);
    mac.local.insert("pref/typing_wpm".into(), json!(40));
    linux.invite(&mut mac);
    linux.sync();
    assert_eq!(linux.local, mac.local);
    assert_eq!(mac.local["pref/typing_wpm"], 80);
    assert_eq!(
        mac.local["vocab/overmind"]["sounds_like"],
        json!(["over mind", "overmined"])
    );
    assert_eq!(mac.local["vocab/manaburn"]["term"], "Manaburn");
}

#[test]
fn removals_stick_and_the_latest_edit_wins_everywhere() {
    let service = RefCell::default();
    let [mut linux, mut mac, mut phone] = trio(&service);
    linux.say("Overmind", &[]);
    linux.say("Manaburn", &[]);
    for _ in 0..2 {
        for peer in [&mut linux, &mut mac, &mut phone] {
            peer.sync();
        }
    }
    // Different words edited at once are all kept, and a removal is final.
    phone.local.remove("vocab/manaburn");
    mac.say("Supercortex", &[]);
    linux.say("Overmind", &["over mind"]);
    for _ in 0..2 {
        for peer in [&mut linux, &mut mac, &mut phone] {
            peer.sync();
        }
    }
    for peer in [&linux, &mac, &phone] {
        assert!(!peer.local.contains_key("vocab/manaburn"));
        assert_eq!(peer.local["vocab/supercortex"]["term"], "Supercortex");
        assert_eq!(peer.local["vocab/overmind"]["sounds_like"][0], "over mind");
    }
    // Idle syncs write nothing, and saying the word again brings it back.
    let writes = service.borrow().writes;
    linux.sync();
    phone.sync();
    assert_eq!(service.borrow().writes, writes);
    mac.say("Manaburn", &[]);
    mac.sync();
    phone.sync();
    assert_eq!(phone.local["vocab/manaburn"]["term"], "Manaburn");
}

#[test]
fn a_failed_save_or_unreadable_setting_is_never_a_removal() {
    let service = RefCell::default();
    let [mut linux, mut mac, _] = trio(&service);
    linux.say("Overmind", &[]);
    linux.local.insert("pref/typing_wpm".into(), json!(70));
    linux.sync();
    // The Mac hears about the word but can't save it, twice.
    assert_eq!(
        mac.receive_only()["settings"]["vocab/overmind"]["term"],
        "Overmind"
    );
    mac.receive_only();
    linux.sync();
    assert_eq!(linux.local["vocab/overmind"]["term"], "Overmind");
    mac.sync();
    mac.local.insert("pref/typing_wpm".into(), Value::Null);
    mac.sync();
    linux.sync();
    assert_eq!(linux.local["pref/typing_wpm"], 70);
}

#[test]
fn a_competing_write_is_merged_and_offline_or_signed_out_use_is_unchanged() {
    let service = RefCell::default();
    let [mut linux, mut mac, _] = trio(&service);
    linux.say("Overmind", &[]);
    linux.sync();
    mac.sync();
    mac.say("Manaburn", &[]);
    mac.sync();
    // Linux read the version before the Mac's write landed.
    let landed = service.borrow().settings.clone().unwrap();
    let mut before = landed.clone();
    before["version"] = json!(1);
    service.borrow_mut().settings = Some(before);
    service.borrow_mut().rival = Some(landed);
    linux.say("Supercortex", &[]);
    linux.sync();
    mac.sync();
    assert_eq!(linux.local.len(), 3);
    assert_eq!(linux.local, mac.local);

    service.borrow_mut().offline = true;
    mac.say("Misty Step", &[]);
    let kept = mac.local.clone();
    assert_eq!(mac.call("sync", "", None), Err(crate::OFFLINE));
    // The edit made offline survives in both places and syncs on return.
    let held = mac.act("local", "")["settings"].clone();
    assert_eq!(held, json!(kept));
    service.borrow_mut().offline = false;
    mac.sync();
    linux.sync();
    assert_eq!(linux.local["vocab/misty step"]["term"], "Misty Step");

    let words = linux.local.clone();
    let left = linux.act("leave", "");
    assert_eq!(left["settings"], json!({}));
    assert_eq!(linux.local, words);
    let signed_out = linux.act("sync", "");
    assert_eq!(signed_out["enrolled"], false);
    assert_eq!(signed_out["settings"], json!({}));
}

#[test]
fn removing_any_device_seals_the_settings_again_without_it() {
    let service = RefCell::default();
    let [mut linux, mut mac, mut phone] = trio(&service);
    linux.say("Overmind", &[]);
    linux.sync();
    mac.sync();
    phone.sync();
    let creator = linux.act("status", "")["device"].clone();
    phone.act("revoke", creator.as_str().unwrap());
    assert_eq!(linux.call("sync", "", None), Err(crate::DENIED));
    assert_eq!(linux.local["vocab/overmind"]["term"], "Overmind");
    phone.sync();
    assert_eq!(service.borrow().settings.as_ref().unwrap()["epoch"], 1);
    mac.say("Manaburn", &[]);
    mac.sync();
    phone.sync();
    assert_eq!(mac.local, phone.local);
    // Tampered settings fail closed and leave this device's words alone.
    let mut bad = service.borrow().settings.clone().unwrap();
    bad["value"] = json!("A".repeat(400));
    bad["version"] = json!(9);
    service.borrow_mut().settings = Some(bad);
    assert_eq!(mac.call("sync", "", None), Err(crate::BAD));
    assert_eq!(service.borrow().settings.as_ref().unwrap()["version"], 9);
}

#[test]
fn an_account_from_before_shared_settings_still_opens() {
    let service = RefCell::default();
    let [linux, _, _] = trio(&service);
    let dir = linux.dir.path().join("Account");
    let login = crate::vault::read(&dir).unwrap().unwrap();
    let mut old = serde_json::to_value(&login).unwrap();
    old.as_object_mut().unwrap().remove("settings");
    old.as_object_mut().unwrap().remove("host");
    old.as_object_mut().unwrap().remove("limit");
    let old: crate::Login = serde_json::from_value(old).unwrap();
    crate::vault::save(&dir, &old).unwrap();
    assert_eq!(linux.act("local", "")["limit"], 1_000_000_000);
    assert_eq!(linux.act("sync", "")["enrolled"], true);
    assert!(service.borrow().settings.is_none());
}

#[test]
fn the_account_limit_comes_from_the_service_or_is_1_gb() {
    let service = RefCell::default();
    let linux = Peer::new(&service);
    assert_eq!(linux.act("local", "")["limit"], 1_000_000_000);
    assert_eq!(linux.act("create", "")["limit"], 1_000_000_000);
    service.borrow_mut().limit = Some(100_000_000_000);
    linux.act("sync", "");
    service.borrow_mut().offline = true;
    assert_eq!(linux.act("local", "")["limit"], 100_000_000_000_u64);
}

#[test]
fn a_sign_in_key_joins_a_new_device_with_no_other_device_present() {
    let service = RefCell::new(Service::default());
    let mut linux = Peer::new(&service);
    linux.act("create", "");
    linux.say("Supercortex", &["super cortex"]);
    linux.sync();
    linux.call("share", "Gemini", Some("fixture-key")).unwrap();
    let made = linux.act("key", "");
    let key = made["key"].as_str().unwrap().to_owned();
    assert!(made["enrolled"] == true && made["signin"].is_string());
    // Only the person holds it: not the service, nor this device afterwards.
    assert!(!service.borrow().seen.contains(&key));
    let secrets: Vec<_> = key.split('.').skip(2).collect();
    assert!(secrets.iter().all(|s| !service.borrow().seen.contains(s)));
    assert!(linux.act("status", "").get("key").is_none());
    assert_eq!(
        linux.call("key", "", None),
        Err("Remove the current sign-in key before creating another.")
    );

    // The first device is gone. The phone signs in alone, in one step.
    let mut phone = Peer::new(&service);
    let view = phone.act("pair", &key);
    assert!(view["enrolled"] == true && view["joining"] == false);
    assert_eq!(view["signin"], made["signin"]);
    phone.sync();
    assert_eq!(phone.local["vocab/supercortex"]["term"], "Supercortex");
    let held = phone.act("status", "");
    assert_eq!(held["credentials"]["Gemini"], "fixture-key");
    // Every device can tell the key from a device, and each has its own identity.
    assert_eq!(held["signin"], made["signin"]);
    assert_eq!(held["devices"].as_array().unwrap().len(), 3);
    assert_ne!(held["device"], made["signin"]);

    // It still works after another device is removed and the keys change.
    phone.act("revoke", made["device"].as_str().unwrap());
    assert!(linux.call("status", "", None).is_err());
    let mut mac = Peer::new(&service);
    mac.act("pair", &key);
    mac.sync();
    assert_eq!(mac.local["vocab/supercortex"]["term"], "Supercortex");

    // Any device can remove the key. It then opens nothing, and others stay.
    let id = made["signin"].as_str().unwrap();
    assert!(mac.act("revoke", id)["signin"].is_null());
    let late = Peer::new(&service);
    assert!(late.call("pair", &key, None).is_err());
    assert_eq!(late.act("local", "")["enrolled"], false);
    phone.sync();
    assert!(
        phone.act("key", "")["key"].is_string(),
        "a new one is allowed"
    );
}

#[test]
fn a_damaged_sign_in_key_or_an_outage_leaves_the_device_signed_out() {
    let service = RefCell::new(Service::default());
    let linux = Peer::new(&service);
    linux.act("create", "");
    let key = linux.act("key", "")["key"].as_str().unwrap().to_owned();
    let phone = Peer::new(&service);
    let swapped = key.replacen(&key[80..84], "AAAA", 1);
    for bad in ["CANTRIPKEY1.", &key[..key.len() - 6], swapped.as_str()] {
        assert!(phone.call("pair", bad, None).is_err(), "{bad}");
    }
    service.borrow_mut().offline = true;
    assert!(phone.call("pair", &key, None).is_err());
    assert_eq!(phone.act("local", "")["enrolled"], false);
    service.borrow_mut().offline = false;
    assert_eq!(phone.act("pair", &key)["enrolled"], true);
}
