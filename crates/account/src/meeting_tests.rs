//! Meetings and recordings without words, as another device receives them.
use super::*;
use std::fs;

const START: u64 = 1_797_000_000_000;

fn wav(path: &Path, samples: &[i16], float: bool, stale: bool) {
    let width: u16 = if float { 4 } else { 2 };
    let body: Vec<u8> = if float {
        let loud = samples.iter().map(|s| f32::from(*s) / f32::from(i16::MAX));
        loud.flat_map(f32::to_le_bytes).collect()
    } else {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    };
    let size = if stale { 0 } else { body.len() as u32 };
    let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
    out.extend(if float { 3_u16 } else { 1 }.to_le_bytes());
    out.extend(1_u16.to_le_bytes());
    out.extend(16_000_u32.to_le_bytes());
    out.extend((16_000 * u32::from(width)).to_le_bytes());
    out.extend(width.to_le_bytes());
    out.extend((width * 8).to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(body);
    fs::write(path, out).unwrap();
}
fn meeting(root: &Path, start: u64, status: &str, words: &str, call: &[i16], mic: &[i16]) {
    let id = format!("{start}-42");
    let folder = root.join("meetings").join(&id);
    fs::create_dir_all(&folder).unwrap();
    // The microphone began a quarter of a second after the call.
    let details = json!({"id":id,"status":status,"created_at_ms":start,"export_path":"/home/private",
        "system":{"samples":call.len(),"first_arrival_us":1_500_000},
        "microphone":{"samples":mic.len(),"first_arrival_us":1_750_000}});
    fs::write(folder.join("manifest.json"), details.to_string()).unwrap();
    fs::write(folder.join("transcript.md"), words).unwrap();
    wav(&folder.join("system.wav"), call, true, true);
    wav(&folder.join("microphone.wav"), mic, false, false);
}
fn pair(service: &RefCell<Service>) -> [Peer<'_>; 2] {
    let [one, mut two] = [(); 2].map(|()| Peer::new(service));
    one.act("create", "");
    one.invite(&mut two);
    one.act("send", "all");
    [one, two]
}
fn received(peer: &Peer) -> Vec<Value> {
    peer.act("sync", "")["notes"].as_array().unwrap().clone()
}
fn sound(peer: &Peer, note: &Value) -> Vec<u8> {
    let view = peer.act("audio", note["id"].as_str().unwrap());
    fs::read(view["path"].as_str().unwrap()).unwrap()
}

#[test]
fn a_meeting_arrives_as_a_note_with_both_sides_in_one_sound_file() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    let call: Vec<i16> = (0..9000).map(|i| (i % 300) * 20).collect();
    let mic: Vec<i16> = (0..8000).map(|i| (i % 170) * -30).collect();
    let words = "# Budget review\n\n**00:00 Priya**  Shall we begin?\n**00:04 You**  Yes.\n";
    meeting(one.dir.path(), START, "complete", words, &call, &mic);
    meeting(
        one.dir.path(),
        START + 1,
        "transcribing",
        words,
        &call,
        &mic,
    );
    one.act("sync", "");
    let notes = received(&two);
    assert_eq!(notes.len(), 1, "one that isn't finished waits");
    assert_eq!(
        notes[0]["texts"],
        json!({"title.txt":"Budget review",
            "final.txt":"**00:00 Priya**  Shall we begin?\n**00:04 You**  Yes."})
    );
    assert_eq!(notes[0]["date"], START as f64 / 1000. - 978_307_200.);
    let file = sound(&two, &notes[0]);
    let heard: Vec<i16> = file[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i16::from_le_bytes(*s))
        .collect();
    let at = |side: &[i16], i: usize| side.get(i).copied().unwrap_or(0);
    let expected: Vec<i16> = (0..12_000)
        .map(|i: usize| at(&call, i) + i.checked_sub(4000).map_or(0, |i| at(&mic, i)))
        .collect();
    assert_eq!(heard, expected);
    assert_eq!(u32::from_le_bytes(file[40..44].try_into().unwrap()), 24_000);

    // A correction replaces it. Audio that expired here stays there.
    let folder = one.dir.path().join(format!("meetings/{START}-42"));
    fs::write(
        folder.join("transcript.md"),
        words.replace("Priya", "Priya N."),
    )
    .unwrap();
    fs::remove_file(folder.join("system.wav")).unwrap();
    fs::remove_file(folder.join("microphone.wav")).unwrap();
    for _ in 0..2 {
        one.act("sync", "");
        let notes = received(&two);
        assert_eq!(notes.len(), 1);
        assert!(
            notes[0]["texts"]["final.txt"]
                .to_string()
                .contains("Priya N.")
        );
        assert_eq!(sound(&two, &notes[0]), file);
    }
}

#[test]
fn a_meeting_without_audio_still_arrives() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    meeting(one.dir.path(), START, "complete", "# Plan\n\nHi", &[], &[]);
    one.act("sync", "");
    let notes = received(&two);
    assert_eq!(notes[0]["texts"]["final.txt"], "Hi");
    assert_eq!(sound(&two, &notes[0]).len(), 3244);
}

#[test]
fn a_recording_without_words_goes_once_it_has_clearly_finished() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    record(one.dir.path(), "");
    one.act("sync", "");
    assert!(received(&two).is_empty(), "its words may be on the way");
    let captured = one.dir.path().join("archive/1697445513059-1-0/captured");
    let file = fs::File::options().write(true).open(captured).unwrap();
    file.set_modified(std::time::UNIX_EPOCH).unwrap();
    one.act("sync", "");
    let notes = received(&two);
    assert_eq!(notes[0]["texts"], json!({"title.txt":"Audio recording"}));
    assert_eq!(sound(&two, &notes[0]).len(), 64_044);
    // The words come later, into the same note. Until then they are missed.
    let folder = one.dir.path().join("archive/1697445513059-1-0");
    assert_eq!(one.act("unsent", "")["unsent"], "words");
    let receipt = folder.join("transcription.json");
    fs::write(&receipt, r#"{"previous":""}"#).unwrap();
    assert_eq!(one.act("unsent", "")["unsent"], "words");
    fs::write(folder.join("raw.txt"), "Late words").unwrap();
    assert_eq!(one.act("unsent", "")["unsent"], "ready");
    one.act("sync", "");
    // The receipt stays while the chosen edit is on its way.
    assert_eq!(one.act("unsent", "")["unsent"], "words");
    fs::remove_file(receipt).unwrap();
    assert!(!unsent(&one));
    let notes = received(&two);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["texts"], json!({"raw.txt":"Late words"}));
}

#[test]
fn a_recording_in_which_nobody_spoke_stays_on_the_phone() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    record(one.dir.path(), "");
    let folder = one.dir.path().join("archive/1697445513059-1-0");
    assert_eq!(one.act("unsent", "")["unsent"], "words");
    let receipt = r#"{"previous":"","failure":"noWords"}"#;
    fs::write(folder.join("transcription.json"), receipt).unwrap();
    assert!(!unsent(&one));
    let file = fs::File::options()
        .write(true)
        .open(folder.join("captured"));
    file.unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    one.act("sync", "");
    assert!(received(&two).is_empty() && !unsent(&one));
    // Any other failure must not keep it here.
    let receipt = r#"{"previous":"","failure":"recognition"}"#;
    fs::write(folder.join("transcription.json"), receipt).unwrap();
    assert_eq!(one.act("unsent", "")["unsent"], "ready");
    one.act("sync", "");
    assert!(received(&two).len() == 1 && !unsent(&one));
    // It had gone before the phone listened to it. Then its copy goes away,
    // but not the sound another note shares with it.
    let twin = one.dir.path().join("archive/1697445513060-1-0");
    fs::create_dir(&twin).unwrap();
    fs::copy(folder.join("audio.wav"), twin.join("audio.wav")).unwrap();
    fs::write(twin.join("captured"), "").unwrap();
    fs::write(twin.join("raw.txt"), "Spoken").unwrap();
    one.act("sync", "");
    assert_eq!(received(&two).len(), 2);
    let receipt = r#"{"previous":"","failure":"noWords"}"#;
    fs::write(folder.join("transcription.json"), receipt).unwrap();
    service.borrow_mut().offline = true;
    assert_eq!(one.act("unsent", "")["unsent"], "ready");
    assert!(one.call("sync", "", None).is_err() && unsent(&one));
    service.borrow_mut().offline = false;
    one.act("sync", "");
    assert!(!unsent(&one) && folder.join("audio.wav").exists());
    let notes = received(&two);
    assert!(notes.len() == 1 && notes[0]["texts"]["raw.txt"] == "Spoken");
    assert_eq!(sound(&two, &notes[0]).len(), 64_044);
    // Words found by a later try bring it back.
    fs::write(folder.join("raw.txt"), "Whispered").unwrap();
    fs::remove_file(folder.join("transcription.json")).unwrap();
    one.act("sync", "");
    assert!(!unsent(&one) && received(&two).len() == 2);
}

fn unsent(peer: &Peer) -> bool {
    !peer.act("unsent", "")["unsent"].is_null()
}

#[test]
fn a_device_knows_offline_whether_a_note_still_has_to_go() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    assert!(!unsent(&one));
    record(one.dir.path(), "Said on a walk");
    service.borrow_mut().offline = true;
    assert!(unsent(&one) && one.call("sync", "", None).is_err() && unsent(&one));
    one.call("send", "off", None).unwrap_err();
    service.borrow_mut().offline = false;
    one.act("sync", "");
    assert!(!unsent(&one) && received(&two).len() == 1);
    one.act("forget", "1697445513059-1-0");
    fs::remove_dir_all(one.dir.path().join("archive/1697445513059-1-0")).unwrap();
    assert!(unsent(&one), "the account copy has to go");
    one.act("sync", "");
    assert!(!unsent(&one) && received(&two).is_empty());
    record(one.dir.path(), "Not shared");
    one.act("send", "off");
    assert!(!unsent(&one));
    assert!(Peer::new(&service).act("unsent", "")["unsent"].is_null());
}

#[test]
fn a_connection_lost_at_any_moment_neither_loses_nor_doubles_a_note() {
    for arrives in [false, true] {
        for at in 0.. {
            let service = RefCell::default();
            let [one, two] = pair(&service);
            record(one.dir.path(), "Said once");
            let file = one.dir.path().join("archive/1697445513059-1-0/audio.wav");
            let mut long = fs::read(&file).unwrap();
            long.resize(600_000, 7);
            long[599_999] = 9;
            fs::write(&file, &long).unwrap();
            service.borrow_mut().drops = Some((at, arrives));
            for _ in 0..3 {
                let _ = one.call("sync", "", None);
            }
            let reached = service.borrow().drops.unwrap().0 == 0;
            // It never takes a note for sent that the account doesn't have.
            let arrived = service.borrow().notes.len() == 1 && service.borrow().audio.len() == 2;
            assert!(unsent(&one) || arrived);
            service.borrow_mut().drops = None;
            for _ in 0..4 {
                one.act("sync", "");
            }
            assert!(!unsent(&one));
            let notes = received(&two);
            assert_eq!(notes.len(), 1, "request {at}");
            assert_eq!(notes[0]["texts"]["raw.txt"], "Said once");
            assert_eq!(sound(&two, &notes[0]), long);
            assert_eq!(service.borrow().audio.len(), 2);
            if !reached {
                assert!(at > 8, "every request was tried");
                break;
            }
        }
    }
}

#[test]
fn a_dictation_kept_from_history_goes_too() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    record(one.dir.path(), "From before the archive");
    let archive = one.dir.path().join("archive");
    let kept = archive.join("history-1697445513059-7");
    fs::rename(archive.join("1697445513059-1-0"), kept).unwrap();
    one.act("sync", "");
    let notes = received(&two);
    assert_eq!(notes[0]["texts"]["raw.txt"], "From before the archive");
    let date = notes[0]["date"].as_f64().unwrap();
    assert!((date - 719_138_313.059).abs() < 0.001);
    assert_eq!(sound(&two, &notes[0]).len(), 64_044);
}

#[test]
fn a_new_dictation_does_not_wait_for_a_long_upload() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    record(one.dir.path(), "Old and long");
    let old = one.dir.path().join("archive/1697445513059-1-0");
    let mut long = fs::read(old.join("audio.wav")).unwrap();
    long.resize(2_000_000, 9);
    fs::write(old.join("audio.wav"), &long).unwrap();
    assert_eq!(one.act("sync", "")["more"], true);
    assert!(received(&two).is_empty(), "a turn ends before the upload");
    let new = one.dir.path().join("archive/1797445513059-1-0");
    fs::create_dir(&new).unwrap();
    for name in ["audio.wav", "raw.txt", "captured"] {
        fs::copy(old.join(name), new.join(name)).unwrap();
    }
    fs::write(new.join("audio.wav"), &long[..64_044]).unwrap();
    fs::write(new.join("raw.txt"), "New and short").unwrap();
    one.act("sync", "");
    assert_eq!(received(&two)[0]["texts"]["raw.txt"], "New and short");
    for _ in 0..3 {
        one.act("sync", "");
    }
    let notes = received(&two);
    assert_eq!(notes.len(), 2);
    assert_eq!(sound(&two, &notes[1]), long);

    // Many short ones take turns too.
    for at in 1..=3 {
        let more = one
            .dir
            .path()
            .join(format!("archive/{}-1-0", 1797445513059_u64 + at));
        fs::create_dir(&more).unwrap();
        for name in ["audio.wav", "raw.txt", "captured"] {
            fs::copy(new.join(name), more.join(name)).unwrap();
        }
    }
    for sent in 3..=5 {
        one.act("sync", "");
        assert_eq!(received(&two).len(), sent);
    }
}

#[test]
fn deleting_a_recording_removes_its_account_copy_and_nothing_else() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    record(one.dir.path(), "Kept");
    let archive = one.dir.path().join("archive");
    let gone = archive.join("1797445513059-1-0");
    fs::create_dir(&gone).unwrap();
    for name in ["audio.wav", "raw.txt", "captured"] {
        fs::copy(
            archive.join("1697445513059-1-0").join(name),
            gone.join(name),
        )
        .unwrap();
    }
    fs::write(gone.join("raw.txt"), "Deleted").unwrap();
    meeting(
        one.dir.path(),
        START,
        "complete",
        "# Call\n\nHello",
        &[100; 900],
        &[50; 900],
    );
    for _ in 0..4 {
        one.act("sync", "");
    }
    let notes = received(&two);
    assert_eq!(notes.len(), 3);
    let copies: Vec<_> = notes
        .iter()
        .map(|note| {
            sound(&two, note);
            two.dir
                .path()
                .join(format!("Account/{}.wav", note["id"].as_str().unwrap()))
        })
        .collect();
    assert!(copies.iter().all(|copy| copy.exists()));

    // A folder that is only missing keeps its copy.
    let aside = one.dir.path().join("aside");
    fs::rename(&gone, &aside).unwrap();
    one.act("sync", "");
    assert_eq!(received(&two).len(), 3);

    // Deleted offline, while sharing is off. Both dictations have the same audio.
    one.act("send", "off");
    service.borrow_mut().offline = true;
    one.act("forget", "1797445513059-1-0");
    assert!(one.call("sync", "", None).is_err());
    service.borrow_mut().offline = false;
    one.act("sync", "");
    let left = received(&two);
    assert_eq!(left.len(), 2);
    assert!(
        left.iter()
            .all(|note| note["texts"]["raw.txt"] != "Deleted")
    );
    let kept = left
        .iter()
        .find(|n| n["texts"]["raw.txt"] == "Kept")
        .unwrap();
    assert_eq!(sound(&two, kept).len(), 64_044);
    let there = copies.iter().filter(|copy| copy.exists()).count();
    assert_eq!(there, 2, "the other device drops its download too");

    // The meeting's own audio goes with it, and a deletion that was undone doesn't count.
    let blocks = service.borrow().audio.len();
    fs::remove_dir_all(one.dir.path().join(format!("meetings/{START}-42"))).unwrap();
    one.act("forget", &format!("{START}-42"));
    one.act("forget", "1697445513059-1-0");
    one.act("sync", "");
    assert_eq!(received(&two).len(), 1);
    assert!(service.borrow().audio.len() < blocks);

    // Putting it back sends it again.
    fs::rename(&aside, &gone).unwrap();
    one.act("send", "all");
    for _ in 0..2 {
        one.act("sync", "");
    }
    assert_eq!(received(&two).len(), 2);
    let marks = fs::read_dir(one.dir.path().join("Account")).unwrap();
    let mut marks = marks.map(|f| f.unwrap().file_name().into_string().unwrap());
    assert!(!marks.any(|name| name.ends_with(".deleted")));
    for bad in ["", "../archive", "a/b", ".hidden"] {
        assert!(one.call("forget", bad, None).is_err());
    }
}

#[test]
fn summaries_arrive_after_the_words_without_replacing_them() {
    let service = RefCell::default();
    let [one, two] = pair(&service);
    let base = one.dir.path();
    record(base, "Bring plates");
    one.act("sync", "");
    let original = received(&two);
    fs::write(
        base.join("archive/1697445513059-1-0/final.txt"),
        "Bring plates.",
    )
    .unwrap();
    fs::write(
        base.join("archive/1697445513059-1-0/summary.json"),
        r#"{"title":"Picnic","summary":"Pack crockery."}"#,
    )
    .unwrap();
    one.act("sync", "");
    let updated = received(&two);
    assert_eq!(updated.len(), 1);
    assert_eq!(updated[0]["id"], original[0]["id"]);
    assert_eq!(updated[0]["texts"]["raw.txt"], "Bring plates");
    assert_eq!(updated[0]["texts"]["title.txt"], "Picnic");
    assert_eq!(updated[0]["texts"]["summary.txt"], "Pack crockery.");
    meeting(
        base,
        START,
        "complete",
        "# Meeting\n\nBring forks.",
        &[],
        &[],
    );
    let folder = base.join(format!("meetings/{START}-42"));
    let path = folder.join("manifest.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    m["notes"] = json!({"title":"Lunch","summary":"Pack forks.","written_by":{"writer":"helium"}});
    m["title"] = json!("My title");
    for (source, title) in [("default", "Lunch"), ("user", "My title")] {
        m["title_source"] = json!(source);
        fs::write(&path, m.to_string()).unwrap();
        one.act("sync", "");
        let notes = received(&two);
        let t = &notes.iter().find(|n| n["id"] != original[0]["id"]).unwrap()["texts"];
        assert_eq!(t["final.txt"], "Bring forks.");
        assert_eq!(t["title.txt"], title);
        assert_eq!(t["summary.txt"], "Pack forks.");
    }
}
