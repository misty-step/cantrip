//! OS-free helpers for the macOS backend, compiled on macOS and in Linux test
//! builds so their behavior is proven without a Mac: UTF-16 ↔ char ranges for
//! AX, AX error interpretation, chord → key-code names, meter scaling, a
//! streaming downmix/resampler and a crash-tolerant PCM16 WAV writer, Cocoa ↔
//! top-left coordinate conversion, and the pasteboard / aggregate-device
//! constants. Nothing here calls an Apple API.

use crate::platform::heartbeat::Latch;
use cantrip_core::ports::{FieldSupport, InsertResult};
use cantrip_core::shortcut::Chord;
use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

// ───────────────────────────── AX text ranges ─────────────────────────────

/// Convert an AX (UTF-16 code unit) range in `text` to a char range. `None`
/// when the range is out of bounds or splits a surrogate pair — callers then
/// treat the field as unreadable rather than guessing.
pub fn utf16_range_to_chars(text: &str, location: usize, length: usize) -> Option<(usize, usize)> {
    let end16 = location.checked_add(length)?;
    let mut units = 0usize;
    let mut start = None;
    let mut end = None;
    for (ci, ch) in text.chars().enumerate() {
        if units == location && start.is_none() {
            start = Some(ci);
        }
        if units == end16 && end.is_none() {
            end = Some(ci);
        }
        if units > end16 {
            break;
        }
        units += ch.len_utf16();
    }
    let total_chars = text.chars().count();
    if units == location && start.is_none() {
        start = Some(total_chars);
    }
    if units == end16 && end.is_none() {
        end = Some(total_chars);
    }
    match (start, end) {
        (Some(s), Some(e)) if s <= e => Some((s, e)),
        _ => None,
    }
}

/// Number of UTF-16 code units in `text` (what kAXNumberOfCharacters counts).
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The value read is complete when its UTF-16 length equals the field's
/// reported kAXNumberOfCharacters.
pub fn value_is_complete(text: &str, reported_chars: Option<i64>) -> bool {
    matches!(reported_chars, Some(n) if n >= 0 && n as usize == utf16_len(text))
}

// ───────────────────────────── AX errors ─────────────────────────────

pub const AX_SUCCESS: i32 = 0;
pub const AX_FAILURE: i32 = -25200;
pub const AX_ILLEGAL_ARGUMENT: i32 = -25201;
pub const AX_INVALID_ELEMENT: i32 = -25202;
pub const AX_CANNOT_COMPLETE: i32 = -25204;
pub const AX_ATTRIBUTE_UNSUPPORTED: i32 = -25205;
pub const AX_NOT_IMPLEMENTED: i32 = -25208;
pub const AX_API_DISABLED: i32 = -25211;
pub const AX_NO_VALUE: i32 = -25212;

/// Map the result of setting kAXSelectedText. Only errors that the AX server
/// returns *before* touching the field count as a refusal (tier 2 may follow);
/// anything else (timeouts, generic failure) may have changed it.
pub fn classify_insert(code: i32) -> InsertResult {
    match code {
        AX_SUCCESS => InsertResult::Done,
        AX_ATTRIBUTE_UNSUPPORTED | AX_API_DISABLED | AX_NOT_IMPLEMENTED | AX_ILLEGAL_ARGUMENT => {
            InsertResult::Refused
        }
        _ => InsertResult::Ambiguous,
    }
}

/// Map an AXUIElementIsAttributeSettable(kAXSelectedText) answer.
pub fn classify_support(code: i32, settable: bool) -> FieldSupport {
    match code {
        AX_SUCCESS if settable => FieldSupport::DirectInsert,
        AX_SUCCESS | AX_ATTRIBUTE_UNSUPPORTED | AX_NO_VALUE | AX_NOT_IMPLEMENTED => {
            FieldSupport::NoDirectInsert
        }
        // Destroyed element, hung app, or any other failure: it no longer answers.
        AX_INVALID_ELEMENT | AX_CANNOT_COMPLETE => FieldSupport::Gone,
        _ => FieldSupport::Gone,
    }
}

// ───────────────────────────── shortcut ─────────────────────────────

/// Virtual key code of `V` on the ANSI layout (kVK_ANSI_V), for ⌘V.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const KVK_ANSI_V: u16 = 9;

/// The W3C `KeyboardEvent.code` name (as `keyboard_types::Code` parses it) for
/// a chord key name, or `None` when Cantrip cannot register it.
pub fn chord_key_code_name(key: &str) -> Option<String> {
    let k = key.trim();
    let named = match k {
        "Space" => Some("Space"),
        "Enter" | "Return" => Some("Enter"),
        "Tab" => Some("Tab"),
        "Backspace" => Some("Backspace"),
        "Delete" => Some("Delete"),
        "Home" => Some("Home"),
        "End" => Some("End"),
        "PageUp" => Some("PageUp"),
        "PageDown" => Some("PageDown"),
        "Up" | "ArrowUp" => Some("ArrowUp"),
        "Down" | "ArrowDown" => Some("ArrowDown"),
        "Left" | "ArrowLeft" => Some("ArrowLeft"),
        "Right" | "ArrowRight" => Some("ArrowRight"),
        "Minus" | "-" => Some("Minus"),
        "Equal" | "=" => Some("Equal"),
        "Comma" | "," => Some("Comma"),
        "Period" | "." => Some("Period"),
        "Slash" | "/" => Some("Slash"),
        "Semicolon" | ";" => Some("Semicolon"),
        "Quote" | "'" => Some("Quote"),
        "Backquote" | "`" => Some("Backquote"),
        "BracketLeft" | "[" => Some("BracketLeft"),
        "BracketRight" | "]" => Some("BracketRight"),
        "Backslash" | "\\" => Some("Backslash"),
        _ => None,
    };
    if let Some(n) = named {
        return Some(n.to_string());
    }
    let mut chars = k.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphabetic() {
            return Some(format!("Key{}", c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return Some(format!("Digit{c}"));
        }
        return None;
    }
    if let Some(n) = k.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        if (1..=20).contains(&n) {
            return Some(format!("F{n}"));
        }
    }
    None
}

/// macOS virtual key code (`kVK_*`, ANSI layout positions) for a code name
/// from [`chord_key_code_name`], for `CGEventSourceKeyState`. The same table
/// the Carbon hot key registration uses, so the heartbeat samples exactly
/// the key that was registered.
pub fn virtual_key_code(code_name: &str) -> Option<u16> {
    const LETTERS: [(char, u16); 26] = [
        ('A', 0x00),
        ('B', 0x0b),
        ('C', 0x08),
        ('D', 0x02),
        ('E', 0x0e),
        ('F', 0x03),
        ('G', 0x05),
        ('H', 0x04),
        ('I', 0x22),
        ('J', 0x26),
        ('K', 0x28),
        ('L', 0x25),
        ('M', 0x2e),
        ('N', 0x2d),
        ('O', 0x1f),
        ('P', 0x23),
        ('Q', 0x0c),
        ('R', 0x0f),
        ('S', 0x01),
        ('T', 0x11),
        ('U', 0x20),
        ('V', 0x09),
        ('W', 0x0d),
        ('X', 0x07),
        ('Y', 0x10),
        ('Z', 0x06),
    ];
    const DIGITS: [u16; 10] = [0x1d, 0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1a, 0x1c, 0x19];
    const FKEYS: [u16; 20] = [
        0x7a, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6d, 0x67, 0x6f, 0x69, 0x6b, 0x71,
        0x6a, 0x40, 0x4f, 0x50, 0x5a,
    ];
    if let Some(c) = code_name.strip_prefix("Key") {
        let mut cs = c.chars();
        if let (Some(c), None) = (cs.next(), cs.next()) {
            return LETTERS.iter().find(|(l, _)| *l == c).map(|(_, k)| *k);
        }
    }
    if let Some(d) = code_name
        .strip_prefix("Digit")
        .and_then(|d| d.parse::<usize>().ok())
    {
        return DIGITS.get(d).copied();
    }
    if let Some(n) = code_name
        .strip_prefix('F')
        .and_then(|n| n.parse::<usize>().ok())
    {
        return (1..=20).contains(&n).then(|| FKEYS[n - 1]);
    }
    Some(match code_name {
        "Space" => 0x31,
        "Enter" => 0x24,
        "Tab" => 0x30,
        "Backspace" => 0x33,
        "Delete" => 0x75,
        "Home" => 0x73,
        "End" => 0x77,
        "PageUp" => 0x74,
        "PageDown" => 0x79,
        "ArrowLeft" => 0x7b,
        "ArrowRight" => 0x7c,
        "ArrowDown" => 0x7d,
        "ArrowUp" => 0x7e,
        "Minus" => 0x1b,
        "Equal" => 0x18,
        "Comma" => 0x2b,
        "Period" => 0x2f,
        "Slash" => 0x2c,
        "Semicolon" => 0x29,
        "Quote" => 0x27,
        "Backquote" => 0x32,
        "BracketLeft" => 0x21,
        "BracketRight" => 0x1e,
        "Backslash" => 0x2a,
        _ => return None,
    })
}

/// Modifier flags for a chord as (ctrl, alt/option, shift, meta/command).
pub fn chord_modifiers(chord: &Chord) -> (bool, bool, bool, bool) {
    (chord.ctrl, chord.alt, chord.shift, chord.meta)
}

// ───────────────────────────── shortcut heartbeat ─────────────────────────────

/// No chord key registered (virtual key codes are `0..=0x7f`).
pub const NO_KEY: u32 = u32::MAX;

/// The heartbeat's reading of the registered chord key. Without the Input
/// Monitoring grant `CGEventSourceKeyState` reads every key as up, so the
/// grant (`CGPreflightListenEventAccess`) is checked *first* and its absence
/// is "cannot tell" (`None`): a hold is never ended by a blind probe. Only
/// the chord's own key is read, never its modifiers: Carbon reports the
/// release when that key comes up, so letting go of ⌃ or ⌥ first must not
/// end a hold early.
pub fn chord_reading(
    key: u32,
    input_monitoring: impl FnOnce() -> bool,
    key_down: impl FnOnce(u16) -> bool,
) -> Option<bool> {
    if !input_monitoring() {
        return None;
    }
    let key = u16::try_from(key).ok().filter(|k| *k <= 0x7f)?;
    Some(key_down(key))
}

/// The Carbon press latch, generation-tagged so a clear can never erase a
/// newer press. One `AtomicU64`: bit 0 is "latched" (Carbon delivered the
/// chord's press and not yet its release), bits 1..63 count the presses
/// Carbon has delivered. A press moves the generation and latches; a Carbon
/// release unlatches, keeping the generation; the heartbeat's
/// [`CarbonLatch::clear_if_generation`] unlatches only if no press arrived
/// since its snapshot, by compare-and-swap. The HID read the heartbeat makes
/// between its snapshot and its clear is therefore never a race window: a
/// press landing there moves the generation and the clear is a no-op.
#[derive(Debug, Default)]
pub struct CarbonLatch(std::sync::atomic::AtomicU64);

impl CarbonLatch {
    const LATCHED: u64 = 1;

    fn unpack(bits: u64) -> Latch {
        Latch {
            latched: bits & Self::LATCHED != 0,
            generation: bits >> 1,
        }
    }

    fn pack(latch: Latch) -> u64 {
        (latch.generation << 1) | u64::from(latch.latched)
    }

    /// A Carbon hot key event for the chord.
    pub fn on_carbon(&self, pressed: bool) {
        use std::sync::atomic::Ordering::SeqCst;
        if pressed {
            // generation + 1 (wrapping within 63 bits), latched.
            let _ = self.0.fetch_update(SeqCst, SeqCst, |bits| {
                Some((bits >> 1).wrapping_add(1) << 1 | Self::LATCHED)
            });
        } else {
            self.0.fetch_and(!Self::LATCHED, SeqCst);
        }
    }

    /// The latch and the press generation, read together.
    pub fn snapshot(&self) -> Latch {
        Self::unpack(self.0.load(std::sync::atomic::Ordering::SeqCst))
    }

    /// Forget the latch after a reconciled lost release of the press `seen`
    /// names: unlatched only while the state is still exactly `seen`'s
    /// generation. Returns `false` when a newer press has been delivered
    /// since `seen` (its latch is kept); `true` when `seen`'s press is no
    /// longer latched (cleared here, or released by Carbon meanwhile).
    pub fn clear_if_generation(&self, seen: Latch) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        let unlatched = Self::pack(Latch {
            latched: false,
            generation: seen.generation,
        });
        match self.0.compare_exchange(
            Self::pack(Latch {
                latched: true,
                generation: seen.generation,
            }),
            unlatched,
            SeqCst,
            SeqCst,
        ) {
            Ok(_) => true,
            Err(now) => now == unlatched,
        }
    }

    /// The heartbeat's reconcile step: re-read the key, and on a fresh
    /// `Some(false)` clear `seen`'s latch by generation. A blind probe
    /// (`None`) or a key down again never unlatches.
    pub fn reconcile(&self, seen: Latch, fresh: Option<bool>) -> bool {
        fresh == Some(false) && self.clear_if_generation(seen)
    }
}

// ───────────────────────────── audio ─────────────────────────────

/// AVCaptureAudioChannel.averagePowerLevel (dBFS, ≤ 0) → 0..1 meter level.
/// -50 dB and below reads as silence.
pub fn db_to_level(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    ((db + 50.0) / 50.0).clamp(0.0, 1.0)
}

/// Streaming downmix-to-mono + linear resampler to 16 kHz PCM16.
#[derive(Debug)]
pub struct Resampler {
    in_rate: f64,
    out_rate: f64,
    /// Position of the next output sample, in input-sample units, relative to
    /// the start of the pending buffer.
    pos: f64,
    /// Last mono input sample of the previous call (for interpolation).
    prev: f32,
    primed: bool,
}

impl Resampler {
    pub fn new(in_rate: f64, out_rate: f64) -> Self {
        Resampler {
            in_rate: in_rate.max(1.0),
            out_rate: out_rate.max(1.0),
            pos: 0.0,
            prev: 0.0,
            primed: false,
        }
    }

    /// Feed interleaved float frames with `channels` channels; returns PCM16
    /// mono samples at the output rate.
    pub fn process_interleaved(&mut self, data: &[f32], channels: usize) -> Vec<i16> {
        let ch = channels.max(1);
        let mono: Vec<f32> = data
            .chunks_exact(ch)
            .map(|f| f.iter().sum::<f32>() / ch as f32)
            .collect();
        self.process_mono(&mono)
    }

    /// Feed non-interleaved planes (one slice per channel, equal lengths).
    pub fn process_planar(&mut self, planes: &[&[f32]]) -> Vec<i16> {
        if planes.is_empty() {
            return Vec::new();
        }
        let n = planes.iter().map(|p| p.len()).min().unwrap_or(0);
        let mono: Vec<f32> = (0..n)
            .map(|i| planes.iter().map(|p| p[i]).sum::<f32>() / planes.len() as f32)
            .collect();
        self.process_mono(&mono)
    }

    fn process_mono(&mut self, mono: &[f32]) -> Vec<i16> {
        if mono.is_empty() {
            return Vec::new();
        }
        let step = self.in_rate / self.out_rate;
        // Sample i of the virtual buffer: index -1 is `prev`.
        let at = |i: isize, prev: f32| -> f32 {
            if i < 0 {
                prev
            } else {
                mono[i as usize]
            }
        };
        if !self.primed {
            // Start exactly on the first real sample (index 0 of `mono`).
            self.prev = mono[0];
            self.pos = 1.0;
            self.primed = true;
        }
        let mut out = Vec::with_capacity((mono.len() as f64 / step) as usize + 2);
        // `pos` indexes the virtual buffer [prev, mono...]: 0.0 is `prev`.
        while self.pos <= mono.len() as f64 + 1e-9 {
            let p = self.pos - 1.0; // index in mono, may be in [-1, len-1]
            let i0 = p.floor() as isize;
            let frac = (p - i0 as f64) as f32;
            let a = at(i0, self.prev);
            let b = if (i0 + 1) as usize >= mono.len() {
                a
            } else {
                at(i0 + 1, self.prev)
            };
            let v = a + (b - a) * frac;
            out.push(f32_to_i16(v));
            self.pos += step;
        }
        self.pos -= mono.len() as f64;
        self.prev = *mono.last().unwrap();
        out
    }
}

pub fn f32_to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

/// Crash-tolerant streaming 16-bit mono WAV writer: the header is written up
/// front with zero sizes (Cantrip's WAV reader tolerates that after a crash)
/// and patched on `finish`.
#[derive(Debug)]
pub struct WavWriter {
    file: File,
    data_bytes: u64,
}

impl WavWriter {
    pub fn create(path: &Path, rate: u32) -> io::Result<WavWriter> {
        let mut file = File::create(path)?;
        let mut h = Vec::with_capacity(44);
        h.extend_from_slice(b"RIFF");
        h.extend_from_slice(&0u32.to_le_bytes());
        h.extend_from_slice(b"WAVEfmt ");
        h.extend_from_slice(&16u32.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes());
        h.extend_from_slice(&rate.to_le_bytes());
        h.extend_from_slice(&(rate * 2).to_le_bytes());
        h.extend_from_slice(&2u16.to_le_bytes());
        h.extend_from_slice(&16u16.to_le_bytes());
        h.extend_from_slice(b"data");
        h.extend_from_slice(&0u32.to_le_bytes());
        file.write_all(&h)?;
        Ok(WavWriter {
            file,
            data_bytes: 0,
        })
    }

    pub fn write(&mut self, samples: &[i16]) -> io::Result<()> {
        let mut buf = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            buf.extend_from_slice(&s.to_le_bytes());
        }
        self.file.write_all(&buf)?;
        self.data_bytes += buf.len() as u64;
        Ok(())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn samples_written(&self) -> u64 {
        self.data_bytes / 2
    }

    /// Patch sizes and fsync.
    pub fn finish(mut self) -> io::Result<()> {
        let data = self.data_bytes.min(u32::MAX as u64 - 36) as u32;
        self.file.seek(SeekFrom::Start(4))?;
        self.file.write_all(&(36 + data).to_le_bytes())?;
        self.file.seek(SeekFrom::Start(40))?;
        self.file.write_all(&data.to_le_bytes())?;
        self.file.sync_all()
    }
}

// ───────────────────────────── geometry ─────────────────────────────

/// Convert a Cocoa point (origin bottom-left of the primary screen, y up) to
/// top-left logical coordinates (y down) given the primary screen height.
pub fn cocoa_to_top_left(primary_height: f64, x: f64, y: f64) -> (f64, f64) {
    (x, primary_height - y)
}

/// HUD anchor: bottom-centre of a visible frame given in Cocoa coordinates
/// (x, y, w, h), converted to top-left logical coordinates, lifted by
/// `margin` points from the bottom edge.
pub fn hud_anchor_from_visible_frame(
    primary_height: f64,
    frame: (f64, f64, f64, f64),
    margin: f64,
) -> (f32, f32) {
    let (x, y, w, _h) = frame;
    let (tx, ty) = cocoa_to_top_left(primary_height, x + w / 2.0, y + margin);
    (tx as f32, ty as f32)
}

/// Whether Cocoa point (px, py) lies within frame (x, y, w, h).
pub fn frame_contains(frame: (f64, f64, f64, f64), px: f64, py: f64) -> bool {
    let (x, y, w, h) = frame;
    px >= x && px <= x + w && py >= y && py <= y + h
}

// ───────────────────────────── pasteboard / Core Audio data ─────────────────────────────

/// nspasteboard.org markers: clipboard managers skip transient and concealed
/// items, so Cantrip's dictation does not enter clipboard histories.
pub const PB_TRANSIENT: &str = "org.nspasteboard.TransientType";
pub const PB_CONCEALED: &str = "org.nspasteboard.ConcealedType";
pub const PB_PLAIN_TEXT: &str = "public.utf8-plain-text";

/// The types Cantrip writes for one dictation.
pub fn pasteboard_types(transient: bool) -> Vec<&'static str> {
    let mut v = vec![PB_PLAIN_TEXT];
    if transient {
        v.push(PB_TRANSIENT);
        v.push(PB_CONCEALED);
    }
    v
}

/// UID of Cantrip's private tap aggregate device for one meeting.
pub fn aggregate_uid(pid: u32, n: u64) -> String {
    format!("io.mistystep.cantrip.meeting-tap.{pid}.{n}")
}

/// Instance discriminator surviving PID reuse.
pub fn app_instance(pid: u32, launch_unix: Option<f64>) -> String {
    match launch_unix {
        Some(t) => format!("{pid}:{}", t.round() as i64),
        None => format!("{pid}:?"),
    }
}

/// Convert a Core Audio four-char code to a string (for error messages).
pub fn fourcc(code: i32) -> String {
    let b = code.to_be_bytes();
    if b.iter().all(|c| c.is_ascii_graphic()) {
        String::from_utf8_lossy(&b).into_owned()
    } else {
        code.to_string()
    }
}

// ───────────────────────────── status item clicks ─────────────────────────────

/// What a click on the menu-bar status item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayClick {
    /// Activate Cantrip and toggle the popover.
    Popover,
    /// Open the native menu (Start/Stop Dictation … Quit Cantrip).
    Menu,
}

/// `NSEventType` raw values the status button reports (`sendActionOn`
/// left- and right-mouse-up) and the `NSEventModifierFlags` Control bit.
pub const EVENT_LEFT_MOUSE_UP: usize = 2;
pub const EVENT_RIGHT_MOUSE_DOWN: usize = 3;
pub const EVENT_RIGHT_MOUSE_UP: usize = 4;
pub const MODIFIER_CONTROL: usize = 1 << 18;

/// Classify the event that fired the status button's action: a right click
/// (or a Control-click, the one-button equivalent) opens the menu; anything
/// else (a left click, or no current event at all, e.g. VoiceOver press)
/// opens the popover.
pub fn tray_click(event_type: Option<usize>, modifiers: usize) -> TrayClick {
    match event_type {
        Some(EVENT_RIGHT_MOUSE_UP | EVENT_RIGHT_MOUSE_DOWN) => TrayClick::Menu,
        Some(EVENT_LEFT_MOUSE_UP) if modifiers & MODIFIER_CONTROL != 0 => TrayClick::Menu,
        _ => TrayClick::Popover,
    }
}

/// The native status-item menu, top to bottom: `(title, key equivalent)`,
/// `None` for a separator. ⌘Q quits; the first label follows recording.
pub fn tray_menu(recording: bool) -> [Option<(&'static str, &'static str)>; 7] {
    [
        Some((
            if recording {
                "Stop Dictation"
            } else {
                "Start Dictation"
            },
            "",
        )),
        Some(("Copy Last Dictation", "")),
        Some(("Re-Transcribe Last", "")),
        None,
        Some(("Settings…", ",")),
        None,
        Some(("Quit Cantrip", "q")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chord_key_has_a_virtual_key_code() {
        // kVK_Space, kVK_ANSI_A / _Z / _0 / _9, kVK_F1 / F20, kVK_Return.
        assert_eq!(virtual_key_code("Space"), Some(0x31));
        assert_eq!(virtual_key_code("KeyA"), Some(0x00));
        assert_eq!(virtual_key_code("KeyZ"), Some(0x06));
        assert_eq!(virtual_key_code("Digit0"), Some(0x1d));
        assert_eq!(virtual_key_code("Digit9"), Some(0x19));
        assert_eq!(virtual_key_code("F1"), Some(0x7a));
        assert_eq!(virtual_key_code("F20"), Some(0x5a));
        assert_eq!(virtual_key_code("Enter"), Some(0x24));
        assert_eq!(virtual_key_code("F21"), None);
        assert_eq!(virtual_key_code("Escape"), None);
        let mut names: Vec<String> = ["Space", "Enter", "Tab", "Backspace", "Delete", "Home"]
            .iter()
            .chain(&["End", "PageUp", "PageDown", "Up", "Down", "Left", "Right"])
            .chain(&["-", "=", ",", ".", "/", ";", "'", "`", "[", "]", "\\"])
            .map(|s| s.to_string())
            .collect();
        names.extend(('a'..='z').chain('0'..='9').map(String::from));
        names.extend((1..=20).map(|n| format!("F{n}")));
        let mut codes = std::collections::HashSet::new();
        for key in names {
            let name = chord_key_code_name(&key).unwrap();
            let code = virtual_key_code(&name).unwrap_or_else(|| panic!("{key} → {name}"));
            assert!(codes.insert(code), "{key}: duplicate code {code:#x}");
        }
    }

    #[test]
    fn utf16_ranges_map_emoji_and_combining_marks_to_chars() {
        let t = "a😀e\u{301}b"; // a, 😀 (2 units), e, ◌́, b
        assert_eq!(utf16_len(t), 6);
        assert_eq!(utf16_range_to_chars(t, 0, 0), Some((0, 0)));
        assert_eq!(utf16_range_to_chars(t, 1, 2), Some((1, 2)));
        assert_eq!(utf16_range_to_chars(t, 3, 2), Some((2, 4)));
        assert_eq!(utf16_range_to_chars(t, 6, 0), Some((5, 5)));
        // Splitting the surrogate pair or overrunning is unreadable.
        assert_eq!(utf16_range_to_chars(t, 2, 0), None);
        assert_eq!(utf16_range_to_chars(t, 5, 2), None);
    }

    #[test]
    fn completeness_needs_exact_utf16_count() {
        assert!(value_is_complete("a😀", Some(3)));
        assert!(!value_is_complete("a😀", Some(2)));
        assert!(!value_is_complete("abc", None));
    }

    #[test]
    fn only_pre_change_ax_errors_are_refusals() {
        assert_eq!(classify_insert(AX_SUCCESS), InsertResult::Done);
        assert_eq!(
            classify_insert(AX_ATTRIBUTE_UNSUPPORTED),
            InsertResult::Refused
        );
        assert_eq!(classify_insert(AX_API_DISABLED), InsertResult::Refused);
        assert_eq!(classify_insert(AX_CANNOT_COMPLETE), InsertResult::Ambiguous);
        assert_eq!(classify_insert(AX_FAILURE), InsertResult::Ambiguous);
        assert_eq!(
            classify_support(AX_SUCCESS, true),
            FieldSupport::DirectInsert
        );
        assert_eq!(
            classify_support(AX_SUCCESS, false),
            FieldSupport::NoDirectInsert
        );
        assert_eq!(
            classify_support(AX_INVALID_ELEMENT, false),
            FieldSupport::Gone
        );
        assert_eq!(
            classify_support(AX_CANNOT_COMPLETE, true),
            FieldSupport::Gone
        );
    }

    #[test]
    fn chord_keys_map_to_keyboard_codes() {
        assert_eq!(chord_key_code_name("Space").as_deref(), Some("Space"));
        assert_eq!(chord_key_code_name("a").as_deref(), Some("KeyA"));
        assert_eq!(chord_key_code_name("7").as_deref(), Some("Digit7"));
        assert_eq!(chord_key_code_name("F12").as_deref(), Some("F12"));
        assert_eq!(chord_key_code_name("F0"), None);
        assert_eq!(chord_key_code_name("Fn"), None);
        assert_eq!(chord_key_code_name("é"), None);
        assert_eq!(
            chord_modifiers(&Chord::platform_default()),
            (true, true, false, false)
        );
    }

    #[test]
    fn meter_scales_decibels() {
        assert_eq!(db_to_level(0.0), 1.0);
        assert_eq!(db_to_level(-60.0), 0.0);
        assert!((db_to_level(-25.0) - 0.5).abs() < 1e-6);
        assert_eq!(db_to_level(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn resampler_48k_stereo_to_16k_mono_keeps_duration_across_chunks() {
        let mut r = Resampler::new(48_000.0, 16_000.0);
        let mut total = 0;
        for _ in 0..100 {
            // 480 stereo frames (10 ms) of constant 0.5 / -0.5 → mono 0.0..
            let mut buf = Vec::new();
            for _ in 0..480 {
                buf.push(0.5);
                buf.push(0.25);
            }
            let out = r.process_interleaved(&buf, 2);
            assert!(out.iter().all(|&s| (s - f32_to_i16(0.375)).abs() <= 1));
            total += out.len();
        }
        // One second in, 16 000 ± 1 samples out.
        assert!((15_999..=16_001).contains(&total), "{total}");
    }

    #[test]
    fn resampler_planar_matches_interleaved() {
        let l = [0.1f32, 0.2, 0.3, 0.4];
        let rr = [0.3f32, 0.2, 0.1, 0.0];
        let inter: Vec<f32> = l
            .iter()
            .zip(rr.iter())
            .flat_map(|(a, b)| [*a, *b])
            .collect();
        let a = Resampler::new(16_000.0, 16_000.0).process_planar(&[&l, &rr]);
        let b = Resampler::new(16_000.0, 16_000.0).process_interleaved(&inter, 2);
        assert_eq!(a, b);
        assert_eq!(a.len(), 4);
    }

    #[test]
    fn wav_writer_is_readable_before_and_after_finish() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.wav");
        let mut w = WavWriter::create(&p, 16_000).unwrap();
        w.write(&[1, -2, 3]).unwrap();
        // Unfinalized (crash) file still decodes.
        let (s, rate) = cantrip_core::wav::read_pcm16(&p).unwrap();
        assert_eq!((s, rate), (vec![1, -2, 3], 16_000));
        w.write(&[4]).unwrap();
        assert_eq!(w.samples_written(), 4);
        w.finish().unwrap();
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 8);
        assert_eq!(
            cantrip_core::wav::read_pcm16(&p).unwrap().0,
            vec![1, -2, 3, 4]
        );
    }

    #[test]
    fn geometry_converts_cocoa_to_top_left() {
        assert_eq!(cocoa_to_top_left(900.0, 10.0, 100.0), (10.0, 800.0));
        // Visible frame above an 80-pt dock on a 1440×900 primary screen.
        let a = hud_anchor_from_visible_frame(900.0, (0.0, 80.0, 1440.0, 795.0), 24.0);
        assert_eq!(a, (720.0, 796.0));
        assert!(frame_contains((0.0, 0.0, 10.0, 10.0), 5.0, 5.0));
        assert!(!frame_contains((0.0, 0.0, 10.0, 10.0), 11.0, 5.0));
    }

    #[test]
    fn pasteboard_and_identity_helpers() {
        assert_eq!(pasteboard_types(false), vec![PB_PLAIN_TEXT]);
        assert_eq!(pasteboard_types(true).len(), 3);
        assert_eq!(app_instance(42, Some(1700000000.4)), "42:1700000000");
        assert_ne!(app_instance(42, Some(1.0)), app_instance(42, Some(2.0)));
        assert_eq!(fourcc(0x77686174), "what");
        assert!(aggregate_uid(1, 2).ends_with(".1.2"));
    }

    // ───────── shortcut heartbeat: the macOS probe against the Reconciler ─────────

    use crate::platform::heartbeat::{KeyProbe, Latch, Reconciler, PERIOD};
    use cantrip_core::shortcut::{HoldOwner, KeyEvent, PressTracker, ShortcutAction};
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    /// Latched by press number `generation`.
    fn held(generation: u64) -> Latch {
        Latch {
            latched: true,
            generation,
        }
    }

    type HidHook = Box<dyn FnOnce(&FakeMac) + Send>;

    /// `MacProbe` with the two Apple calls replaced: the Input Monitoring
    /// grant and the HID-state key reading.
    struct FakeMac {
        key: u32,
        granted: AtomicBool,
        down: AtomicBool,
        latch: CarbonLatch,
        /// One entry per upcoming HID read, run right after it: lets a test
        /// land a Carbon event between the heartbeat's key read and its
        /// latch clear.
        after_hid_read: Mutex<VecDeque<Option<HidHook>>>,
    }
    impl FakeMac {
        fn new(granted: bool) -> Self {
            FakeMac {
                key: u32::from(virtual_key_code("Space").unwrap()),
                granted: AtomicBool::new(granted),
                down: AtomicBool::new(false),
                latch: CarbonLatch::default(),
                after_hid_read: Mutex::new(VecDeque::new()),
            }
        }
        /// The physical key and Carbon's report of it.
        fn press(&self) {
            self.down.store(true, Ordering::SeqCst);
            self.latch.on_carbon(true);
        }
        /// The key comes up but Carbon's release is lost.
        fn lose_release(&self) {
            self.down.store(false, Ordering::SeqCst);
        }
    }
    impl KeyProbe for FakeMac {
        fn chord_held(&self) -> Option<bool> {
            let held = chord_reading(
                self.key,
                || self.granted.load(Ordering::SeqCst),
                |k| {
                    assert_eq!(u32::from(k), self.key, "only the chord's key is read");
                    self.down.load(Ordering::SeqCst)
                },
            );
            let hook = self.after_hid_read.lock().unwrap().pop_front().flatten();
            if let Some(hook) = hook {
                hook(self);
            }
            held
        }
        // Exactly `MacProbe`'s latch and reconcile.
        fn latch(&self) -> Latch {
            self.latch.snapshot()
        }
        fn reconcile_release(&self, seen: Latch) -> bool {
            self.latch.reconcile(seen, self.chord_held())
        }
    }
    impl FakeMac {
        fn latched(&self) -> bool {
            self.latch.snapshot().latched
        }
    }

    fn at(t0: Instant, n: u32) -> Instant {
        t0 + PERIOD * n
    }

    #[test]
    fn no_input_monitoring_grant_reads_cannot_tell_without_touching_the_key() {
        assert_eq!(chord_reading(0x31, || false, |_| panic!("not read")), None);
        assert_eq!(chord_reading(NO_KEY, || true, |_| panic!("not read")), None);
        assert_eq!(chord_reading(0x80, || true, |_| panic!("not read")), None);
        assert_eq!(chord_reading(0x31, || true, |k| k == 0x31), Some(true));
        assert_eq!(chord_reading(0x31, || true, |_| false), Some(false));
    }

    #[test]
    fn carbon_latch_follows_press_release_and_only_a_fresh_up_clears_it() {
        let l = CarbonLatch::default();
        assert_eq!(l.snapshot(), Latch::default());
        l.on_carbon(true);
        let seen = l.snapshot();
        assert_eq!(seen, held(1));
        assert!(!l.reconcile(seen, None), "blind probe never unlatches");
        assert!(l.snapshot().latched);
        assert!(!l.reconcile(seen, Some(true)), "pressed again since");
        assert!(l.snapshot().latched);
        assert!(l.reconcile(seen, Some(false)));
        assert_eq!(
            l.snapshot(),
            Latch {
                latched: false,
                generation: 1
            }
        );
        l.on_carbon(true);
        l.on_carbon(false);
        assert_eq!(
            l.snapshot(),
            Latch {
                latched: false,
                generation: 2
            },
            "Carbon Released keeps the generation"
        );
        assert!(
            !l.clear_if_generation(seen),
            "a stale snapshot never speaks for a newer press"
        );
    }

    #[test]
    fn carbon_latch_clear_is_a_compare_and_swap_on_the_press_generation() {
        let l = CarbonLatch::default();
        l.on_carbon(true);
        let seen = l.snapshot();
        l.on_carbon(true); // a press landed after the snapshot
        assert!(!l.clear_if_generation(seen), "newer press: no-op");
        assert_eq!(l.snapshot(), held(2), "the fresh press keeps its latch");
        assert!(l.clear_if_generation(held(2)));
        assert!(!l.snapshot().latched);
        assert!(
            l.clear_if_generation(held(2)),
            "already unlatched for that press: nothing newer to protect"
        );
        // The generation lives in bits 1..63 and wraps without touching bit 0.
        let l = CarbonLatch(std::sync::atomic::AtomicU64::new(u64::MAX - 1));
        l.on_carbon(true);
        assert_eq!(l.snapshot(), held(0));
    }

    /// The cold verifier's interleaving, with the production latch code:
    /// hold #1's Carbon release is lost; the heartbeat reads the latch, then
    /// two up samples, and at the reconcile step its fresh HID read says
    /// "up" — and a new Carbon press lands right after that read, before the
    /// clear. The clear is a CAS on hold #1's generation, so it is a no-op:
    /// the new press keeps its latch, no synthetic release is sent, and the
    /// streak restarts for the new press.
    #[test]
    fn a_carbon_press_between_the_hid_read_and_the_clear_keeps_its_latch() {
        let t0 = Instant::now();
        let mac = FakeMac::new(true);
        let mut tracker = PressTracker::new();
        mac.press();
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(t0)),
            ShortcutAction::Start
        );
        let mut r = Reconciler::default();
        assert_eq!(r.poll(tracker.hold(), &mac, at(t0, 1)), None, "held");
        mac.lose_release();
        assert_eq!(r.poll(tracker.hold(), &mac, at(t0, 2)), None, "grace");
        assert_eq!(mac.latch.snapshot(), held(1));
        // The poll at period 3 reads the latch (generation 1), samples "up"
        // and decides on a release. Its reconcile re-reads HID ("up"); the
        // user presses again right after that read, before the clear.
        mac.after_hid_read.lock().unwrap().extend([
            None,                                               // the poll's sample
            Some(Box::new(|m: &FakeMac| m.press()) as HidHook), // reconcile
        ]);
        let ev = r.poll(tracker.hold(), &mac, at(t0, 3));
        assert!(
            mac.after_hid_read.lock().unwrap().is_empty(),
            "both reads ran"
        );
        assert_eq!(ev, None, "no release sent over a fresh press");
        let now = mac.latch.snapshot();
        assert!(now.latched, "the fresh press's latch is never lost");
        assert_eq!(now, held(2), "held by the new generation");
        // The new press is physically down; its own release is lost too:
        // the streak restarts for generation 2 and still reconciles.
        // Carbon's Pressed reaches the tracker, which still believes hold
        // #1 down: a repeat, so the same hold-to-talk simply continues.
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(at(t0, 3))),
            ShortcutAction::None
        );
        for n in 4..=8 {
            assert_eq!(r.poll(tracker.hold(), &mac, at(t0, n)), None, "held");
        }
        mac.lose_release();
        assert_eq!(r.poll(tracker.hold(), &mac, at(t0, 9)), None, "grace");
        let ev = r.poll(tracker.hold(), &mac, at(t0, 10)).expect("released");
        assert_eq!(tracker.on_event(ev), ShortcutAction::Stop, "hold ends");
        assert_eq!(
            mac.latch.snapshot(),
            Latch {
                latched: false,
                generation: 2
            }
        );
    }

    /// The streak belongs to one press: a press delivered between two up
    /// samples (its HID read lost the race, so it still reads "up")
    /// restarts the grace instead of completing it.
    #[test]
    fn a_press_delivered_mid_grace_restarts_the_up_streak() {
        let t0 = Instant::now();
        let mac = FakeMac::new(true);
        let mut tracker = PressTracker::new();
        mac.press();
        tracker.on_event(KeyEvent::Pressed(t0));
        let mut r = Reconciler::default();
        for n in 1..=8 {
            assert_eq!(r.poll(tracker.hold(), &mac, at(t0, n)), None, "held");
        }
        mac.lose_release();
        assert_eq!(r.poll(tracker.hold(), &mac, at(t0, 9)), None, "grace");
        mac.latch.on_carbon(true); // generation 2, HID not yet down
        assert_eq!(
            r.poll(tracker.hold(), &mac, at(t0, 10)),
            None,
            "a new press: the streak starts over"
        );
        assert_eq!(mac.latch.snapshot(), held(2));
        let ev = r.poll(tracker.hold(), &mac, at(t0, 11)).expect("released");
        assert!(matches!(ev, KeyEvent::Heartbeat { held: false, .. }));
        assert!(!mac.latched());
    }
    /// Without the grant, a hold whose Carbon release was lost is never
    /// ended by the heartbeat — the probe cannot tell, so it never falsely
    /// unlatches — and the latch stays for the real release.
    #[test]
    fn a_blind_mac_probe_never_ends_a_hold_or_clears_the_latch() {
        let t0 = Instant::now();
        let mac = FakeMac::new(false);
        let mut tracker = PressTracker::new();
        mac.press();
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(t0)),
            ShortcutAction::Start
        );
        mac.lose_release();
        let mut r = Reconciler::default();
        for n in 1..200 {
            assert_eq!(r.poll(tracker.hold(), &mac, at(t0, n)), None);
        }
        assert!(tracker.key_down() && mac.latched());
    }

    /// With the grant, the same lost release ends hold-to-talk within two
    /// 50 ms periods, clears the Carbon latch, and the next press starts a
    /// new take.
    #[test]
    fn a_granted_mac_probe_reconciles_a_lost_carbon_release_within_two_periods() {
        let t0 = Instant::now();
        let mac = FakeMac::new(true);
        let mut tracker = PressTracker::new();
        mac.press();
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(t0)),
            ShortcutAction::Start
        );
        let mut r = Reconciler::default();
        for n in 1..=8 {
            assert_eq!(r.poll(tracker.hold(), &mac, at(t0, n)), None, "held");
        }
        mac.lose_release();
        assert_eq!(r.poll(tracker.hold(), &mac, at(t0, 9)), None, "grace");
        let ev = r.poll(tracker.hold(), &mac, at(t0, 10)).expect("released");
        assert!(matches!(ev, KeyEvent::Heartbeat { held: false, .. }));
        assert_eq!(tracker.on_event(ev), ShortcutAction::Stop, "hold ends");
        assert!(!mac.latched(), "Carbon latch cleared");
        mac.press();
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(at(t0, 12))),
            ShortcutAction::Start
        );
    }

    /// Losing the grant mid-hold (revoked in System Settings) turns the
    /// probe blind: the grace is dropped and the hold is kept.
    #[test]
    fn revoking_input_monitoring_mid_grace_keeps_the_hold() {
        let t0 = Instant::now();
        let mac = FakeMac::new(true);
        let mut tracker = PressTracker::new();
        mac.press();
        tracker.on_event(KeyEvent::Pressed(t0));
        let mut r = Reconciler::default();
        assert_eq!(r.poll(tracker.hold(), &mac, at(t0, 1)), None);
        mac.lose_release();
        assert_eq!(r.poll(tracker.hold(), &mac, at(t0, 2)), None, "grace");
        mac.granted.store(false, Ordering::SeqCst);
        for n in 3..50 {
            assert_eq!(r.poll(tracker.hold(), &mac, at(t0, n)), None);
        }
        assert!(tracker.key_down() && mac.latched());
    }

    /// An IPC hold is never sampled, even with the grant and a stale Carbon
    /// latch from a cancelled physical hold.
    #[test]
    fn a_granted_mac_probe_never_ends_an_ipc_hold() {
        let t0 = Instant::now();
        let mac = FakeMac::new(true);
        let mut tracker = PressTracker::new();
        mac.press();
        tracker.on_event(KeyEvent::Pressed(t0));
        assert_eq!(tracker.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
        mac.lose_release();
        assert_eq!(
            tracker.on_event(KeyEvent::IpcPressed(at(t0, 1))),
            ShortcutAction::Start
        );
        assert_eq!(tracker.hold().owner, HoldOwner::Ipc);
        let mut r = Reconciler::default();
        for n in 2..40 {
            assert_eq!(r.poll(tracker.hold(), &mac, at(t0, n)), None);
        }
        assert_eq!(
            tracker.on_event(KeyEvent::IpcReleased(at(t0, 40))),
            ShortcutAction::Stop
        );
    }

    #[test]
    fn right_and_control_clicks_open_the_menu_left_clicks_the_popover() {
        assert_eq!(tray_click(Some(EVENT_RIGHT_MOUSE_UP), 0), TrayClick::Menu);
        assert_eq!(tray_click(Some(EVENT_RIGHT_MOUSE_DOWN), 0), TrayClick::Menu);
        assert_eq!(
            tray_click(Some(EVENT_LEFT_MOUSE_UP), MODIFIER_CONTROL),
            TrayClick::Menu
        );
        assert_eq!(tray_click(Some(EVENT_LEFT_MOUSE_UP), 0), TrayClick::Popover);
        assert_eq!(
            tray_click(Some(EVENT_LEFT_MOUSE_UP), 1 << 20),
            TrayClick::Popover,
            "Command-click is a plain click"
        );
        assert_eq!(tray_click(None, 0), TrayClick::Popover);
    }

    #[test]
    fn tray_menu_has_dictation_copy_retranscribe_settings_and_cmd_q_quit() {
        let idle: Vec<_> = tray_menu(false).iter().map(|i| i.map(|(t, _)| t)).collect();
        assert_eq!(
            idle,
            [
                Some("Start Dictation"),
                Some("Copy Last Dictation"),
                Some("Re-Transcribe Last"),
                None,
                Some("Settings…"),
                None,
                Some("Quit Cantrip"),
            ]
        );
        assert_eq!(tray_menu(true)[0], Some(("Stop Dictation", "")));
        assert_eq!(tray_menu(false)[6], Some(("Quit Cantrip", "q")));
    }
}
