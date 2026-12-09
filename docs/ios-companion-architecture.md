# iOS companion: architecture note

Status: proposal, December 2026. No iOS code exists yet. This note is
forward-looking v2 design, unlike the v1 history kept elsewhere in `docs/`.
It does not change [Intent](../intent/overview.md) or [DESIGN.md](../DESIGN.md).
Any iOS surface needs its own Intent and DESIGN entries before it ships.

## Goal

A native SwiftUI app for iPhone and iPad that records dictations and meeting
memos with the same zero-loss guarantees as the desktop app:

- the same write-ahead tape,
- the same chunked recognition,
- the same mangle guards,
- the same provider fallback and retention.

Swift owns the UI and the OS. Rust owns every rule a user can observe.

Non-goals for v1 of the companion:

- typing into other apps (iOS has no global keystroke injection; a custom
  keyboard extension is a separate, later decision);
- meeting capture of other apps' audio (iOS gives no system-output tap);
- a second implementation of any `cantrip-core` rule in Swift.

## What is shared, measured today

`cargo check -p cantrip-core --target aarch64-apple-ios` passes now, with two
dead-code warnings. `meeting/archive.rs` gates its atomic publish
(`renameatx_np(RENAME_EXCL)`) on `target_os = "macos"`, so iOS silently falls
back to `How::Direct`. **First change:** gate those items on
`target_vendor = "apple"` (iOS has `renameatx_np`), and add the iOS check to
`scripts/check` next to the macOS type-check.

| Core piece | iOS use | Change needed |
|---|---|---|
| `wav::TapeWriter` (append + `sync_data` per call, saturating size fields) | Durable sink for every mic buffer | None |
| `staging::Staging` (`takes/<id>.wav`, `dictations/<id>/item.json`, crash repair to `Interrupted`) | Take store in the app container | Pass the root explicitly: `default_root()` only knows macOS and Linux |
| `chunker` (180 s windows, 4 s overlap, `unique_parts`, `map_ordered`) | Long-take recognition and parallel cleanup | None |
| `dictation::Dictation` worker (provider fallback, persisted `AcceptedChunk`s, write-ahead `raw_text`/`text`) | The whole take pipeline | None |
| `speech::OpenRouter` (`data_collection: "deny"`, `rewrite_max_tokens`, per-window 4 s rewrite deadline) | Same requests | None |
| `guards` (mangle, dead-mic alarm signal) | Same | None |
| `delivery` (capture → gate → insert or paste) | Copy-only: no foreign field is addressable | iOS `Desktop` port returns no target, so every take is `Copied` |
| `settings::Settings` (`retention_days: None` = keep every take) | Same file, same default | None |

## Binding: UniFFI over a thin FFI crate

Add `crates/ffi` (`cantrip-ffi`, `crate-type = ["staticlib"]`). It depends on
`cantrip-core` and is the only crate with FFI attributes, so the core stays
free of binding concerns. Use UniFFI proc-macros (`#[uniffi::export]`,
`#[uniffi::Object]`, and `#[uniffi::export(with_foreign)]` for traits that Swift
implements).

Why UniFFI rather than a hand-written C ABI:

- the ports are traits with callbacks, and UniFFI generates the vtables, the
  `Arc` lifetimes and the Swift error enums;
- a hand-written C ABI would duplicate `ports.rs` in a header and hand-roll
  ownership across the boundary.

A C ABI stays the fallback if binary size or UniFFI's async model gets in the
way. The surface is small either way.

Exported surface (sketch):

```rust
#[derive(uniffi::Object)]
pub struct CantripSession { /* Arc<Dictation>, Staging, Settings path */ }

#[uniffi::export]
impl CantripSession {
    #[uniffi::constructor]
    fn open(root: String, ports: Arc<dyn IosPorts>) -> Result<Arc<Self>, CoreError>;
    fn start_take(&self) -> Result<TakeHandle, CoreError>;   // creates tape, returns id
    fn append_pcm16(&self, take: &TakeHandle, pcm: Vec<u8>) -> Result<(), CoreError>;
    fn stop_take(&self, take: &TakeHandle);                   // hands the tape to the worker
    fn cancel_take(&self, take: &TakeHandle);
    fn snapshot(&self) -> HudSnapshot;                        // labels from cantrip_core::surface
    fn takes(&self) -> Vec<TakeSummary>;
    fn retranscribe(&self, id: String) -> Result<(), CoreError>;
    fn recopy(&self, id: String) -> Result<bool, CoreError>;
}

#[uniffi::export(with_foreign)]
pub trait IosPorts: Send + Sync {          // implemented in Swift
    fn clipboard_write(&self, text: String) -> bool;           // UIPasteboard
    fn secret(&self, provider: String) -> Option<String>;      // Keychain
    fn local_recognize(&self, wav_path: String) -> LocalResult; // SFSpeechRecognizer, on-device only
    fn notify(&self);                                           // wake SwiftUI
}

/// The core's `ports::Transport`, one method per request shape (URLSession).
#[uniffi::export(with_foreign)]
pub trait IosTransport: Send + Sync {
    /// `Transport::post_json`: OpenRouter only. `body` is the JSON the core
    /// built (`deny` included), sent verbatim with
    /// `Authorization: Bearer <key>` and `Content-Type: application/json`.
    fn post_json(&self, url: String, key: String, body: String, timeout_ms: Option<u64>) -> HttpResult;
    /// `Transport::post_bytes`: binary bodies, sent byte-for-byte with the
    /// given auth header and `Content-Type`; Swift never re-encodes them.
    fn post_bytes(&self, url: String, auth_name: String, auth_value: String,
                  content_type: String, body: Vec<u8>) -> HttpResult;
}

pub enum HttpResult {                     // `Result<HttpReply, TransportError>`
    Reply { status: u16, body: String, retry_after_ms: Option<u64> }, // 4xx/5xx too
    Offline { detail: String },  // DNS / refused / unreachable: nothing was sent
    Failed { detail: String },   // may have been sent
    Timeout,                     // the request's own timeout elapsed
}
```

The requests the core already builds, and the method each one uses:

| Request (core) | Method | Wire shape |
|---|---|---|
| OpenRouter `mai-transcribe-2` (`transcribe_bytes`) | `post_json` | JSON POST to `/audio/transcriptions`, WAV base64 in `input_audio`, `timeout_ms: None` |
| OpenRouter rewrite (`rewrite`) and meeting `chat` | `post_json` | JSON POST to `/chat/completions`, `timeout_ms` = the time the 4 s deadline has left |
| Deepgram Nova-3 (`recognize`) | `post_bytes` | Raw WAV POST to `/v1/listen?model=nova-3&smart_format=true&punctuate=true`, `Authorization: Token <key>`, `Content-Type: audio/wav` |
| ElevenLabs Scribe (`recognize`) | `post_bytes` | `multipart/form-data` POST to `/v1/speech-to-text`, `xi-api-key: <key>`. The core builds the whole body and `Content-Type: multipart/form-data; boundary=cantrip-…` (a `model_id=scribe_v1` field and a `file` part `chunk.wav`, `audio/wav`); Swift sends both unchanged and never adds its own boundary |

`post_bytes` carries no deadline in the core trait. As on desktop (`net.rs`
gives binary POSTs 180 s), the Swift side sets `timeoutInterval = 180`.
`live_words` (streaming preview) keeps the trait's default `None` on iOS in
this version, so previews are off and the final text is unchanged.

Inside `cantrip-ffi`, small adapters turn `IosPorts` and `IosTransport` into
the core's `Clipboard`, `SecretStore`, `Transport` and `LocalRecognizer`. `Recorder` is a
push recorder: Swift owns the engine and Rust owns the tape. That is the only
new port shape. Ship an `XCFramework` built from `aarch64-apple-ios` and
`aarch64-apple-ios-sim`, packaged as a local Swift package.

## Audio: `AVAudioEngine` to a crash-safe tape

```
AVAudioEngine.inputNode ──installTap(bufferSize ≈ 100 ms)──▶ AVAudioConverter
   (48 kHz float, hw format)                                 (16 kHz mono Int16)
        ──▶ bounded SPSC ring (MAX_UNSYNCED = 8 buffers, preallocated)
        ──▶ serial DispatchQueue "tape": drain the ring ──▶ CantripSession.append_pcm16
                                              └─ TapeWriter::append: write, patch
                                                 RIFF/data sizes, sync_data
                                                 (F_FULLFSYNC on Apple)
```

- **Never write on the audio thread.** The tap block copies the converted
  buffer into a preallocated single-producer ring (no allocation, no lock)
  and signals the serial "tape" queue. Order is the ring's order, so the tape
  is the exact concatenation of the buffers.
- **Group commit.** Each pass of the tape queue takes *every* buffer in the
  ring and appends them as one `append_pcm16` call: one write, one size
  patch, one `sync_data`. Rust's `File::sync_data` is `fcntl(F_FULLFSYNC)` on
  Apple targets, so a returned `append` is on stable media, not just in the
  drive cache. A slow sync therefore makes the next batch larger, not the
  backlog longer.
- **Bounded unsynced audio.** A buffer counts as *unsynced* from the moment
  the tap hands it off until the `sync_data` covering it returns, whether it
  is still in the ring or in the batch being written. The ring admits a
  buffer only while fewer than `MAX_UNSYNCED` (8) buffers are unsynced, so at
  every instant at most 8 × 100 ms = 800 ms of handed-off audio (25.6 KB of
  PCM16) is not yet durable. Add the one buffer the tap is still filling,
  and the **crash-loss bound is 900 ms**. That holds for any crash, including
  jetsam or power loss, because everything else was synced. In steady state
  (one `F_FULLFSYNC` shorter than one 100 ms buffer) at most two buffers are
  unsynced, about 200 ms.
- **Backpressure, never silent loss.** The ring only fills if storage stalls
  so long that one sync outlasts about 700 ms of audio. The audio thread
  never blocks and never grows the queue past the bound. Instead the tap
  stops admitting buffers and records the gap, as an interruption does: the
  take is flagged `incident` (which protects it from any retention), the HUD
  shows `Paused — saving fell behind` with the dead-mic alarm, and admission
  resumes once the unsynced count drops to half the bound. The bound is never
  traded for memory.
- **Measure first.** `F_FULLFSYNC` can cost several ms on a real device.
  Record p95 and p99 per batch in the device soak. If p99 approaches the 800
  ms headroom, raise the buffer to 250 ms and `MAX_UNSYNCED` to match. The
  stated bound is always `(MAX_UNSYNCED + 1) × buffer`, and every sync still
  covers every frame.
- **Dead-mic alarm.** `TapeWriter.signal` (`InputSignal`) already measures
  flat input. The Swift HUD reads it through `snapshot()` and plays the same
  1.5 s alarm.
- **File protection.** Store the staging root in Application Support with
  `NSFileProtectionCompleteUntilFirstUserAuthentication`. With `Complete`, a
  background recording would lose write access when the device locks
  mid-take. Exclude the root from iCloud backup unless sync is on.

## Background audio and interruptions

- `Info.plist`: `UIBackgroundModes = [audio]` and
  `NSMicrophoneUsageDescription`. Session category `.record` (dictation) or
  `.playAndRecord` with `.allowBluetooth` (memos with a headset), mode
  `.spokenAudio`. The app records with the screen locked for as long as the
  take runs.
- **Interruption began** (a call, Siri, another app taking the mic): the
  engine stops, but **the `TapeWriter` stays open**. Every buffer so far is
  already durable. The take is flagged `incident` (as the dead-mic path does),
  which protects it from any retention. The HUD shows `Paused — interrupted`.
- **Interruption ended** with `.shouldResume`: restart the engine and keep
  appending to the **same** writer, so the take stays one continuous tape. The
  gap is silence that was never recorded, never fabricated samples. Without
  `.shouldResume`, stop the take normally; recognition runs on what exists.
- **Route change** (AirPods removed): rebuild the converter for the new input
  format, keep the writer, mark the incident.
- **Media services reset** or the process being killed (jetsam, crash, a
  force-quit while recording): on next launch `Staging::open` repairs the tape
  and marks the take `Interrupted`, exactly as on desktop. It appears in
  history with **Re-Transcribe**. Resuming *recording* into a repaired tape
  would need a new `TapeWriter::resume(path)`, because `open` refuses a
  non-empty tape by design. Defer that; a new take is the safe default.

## Recognition: 180 s chunks, parallel cleanup, suspension-safe

This is the unmodified core worker:

1. Tape → 180 s windows with 4 s overlap (`Tape::next_bounds`).
2. Each window goes through the provider chain (Deepgram Nova-3, OpenRouter
   `mai-transcribe-2`, ElevenLabs), with the mangle guard on each reply.
3. Each accepted window is persisted (`AcceptedChunk` in `item.json`) before
   the next one starts.
4. Cleanup rewrites windows on up to `REWRITE_CONCURRENCY` (6) threads, each
   under its own 4 s deadline. A window that fails keeps its raw words. A
   36-minute take cleans in about 1.5 s of wall time at 500 ms per rewrite.
   `OpenRouter::rewrite` also caps the *requests* outstanding at 6: a request
   whose caller timed out keeps its slot until the transport returns, and a
   window waiting for a slot spends its own deadline doing so.
5. `raw_text` and `text` are written to `item.json` before the clipboard
   handoff.

iOS-specific:

- **Leaving the foreground after stop.** Wrap processing in
  `beginBackgroundTask`. If iOS suspends the app before the take finishes, no
  work is lost: the persisted chunk cursor lets the next foreground launch
  resume at the first unaccepted window (Re-Transcribe already resumes). Do
  not use background `URLSession` for STT. Its requests outlive the process
  but cannot run the core's provider fallback or guards.
- **Transport.** Swift `URLSession` behind `IosTransport` (JSON for
  OpenRouter, raw WAV for Deepgram, core-built multipart for ElevenLabs; see
  the table above), with `timeout_ms` passed as `timeoutInterval`. The core's
  watchdog still enforces the deadline and drops late replies. A late rewrite
  holds one of the 6 rewrite slots until `post_json` returns, so the Swift
  side must cancel its `URLSessionTask` at `timeout_ms` rather than let it
  run on. Every request body is built by the core, so
  `provider.data_collection: "deny"` cannot be forgotten in Swift.
- **Local recognition** fails closed, as on desktop. Use
  `SFSpeechRecognizer` only when `supportsOnDeviceRecognition` is true and
  with `requiresOnDeviceRecognition = true`, only with no key or no
  connection, and only after the user grants Speech Recognition.

## Delivery on iOS

There is no addressable foreign target, so the iOS `Desktop` port reports
none. The core's own gate then makes every take copy-only:
`UIPasteboard.general` plus HUD `Copied`. No keystroke is ever sent anywhere.
A later keyboard extension could add a real insert tier behind the same port.

## History, retention and optional sync

- **Retention** is the shared setting: `retention_days: None` keeps every
  tape, raw text and cleaned text until the user deletes it. Show storage use
  in history (about 115 MB per hour of 16 kHz PCM16). Never auto-prune under
  storage pressure. Ask instead.
- **Sync is off by default.** Turning it on is the only way audio leaves the
  device except for STT requests.
- **Layout.** Each device writes only its own subtree:
  `Cantrip/devices/<device-id>/{takes/<id>.wav, dictations/<id>/item.json}`.
  Other devices read it and never write it. This makes sync conflict-free
  without merging: a take is append-only except its `item.json`, and only the
  owning device rewrites that. Take IDs (`pid-nanos-counter`) are unique per
  device, and the device prefix keeps them unique across devices.
- **Transport.** On iOS and macOS, an iCloud Drive ubiquity container, with
  `NSFileCoordinator` for reads and writes. Upload `item.json` only after its
  `.wav` is complete, so a peer never sees text without audio. On Linux, a
  user-chosen folder with the same layout (Syncthing, rsync, a NAS). Cantrip
  itself never talks to a sync server.
- **Desktop import.** The popover lists other devices' takes read-only, with
  **Copy** and **Re-Transcribe**. A Re-Transcribe writes a new local take that
  points at the source take, and leaves the peer's files untouched.

## Build and verification

- `scripts/check` gains
  `cargo clippy -p cantrip-core -p cantrip-ffi --target aarch64-apple-ios -- -D warnings`.
- All core tests already run on Linux, including the stress suite: a 45-min
  tape, a 36-min parallel cleanup, crash repair and retention.
- `cantrip-ffi` gets Rust tests that drive `CantripSession` with fake ports:
  - append from many queues → byte-exact tape;
  - a fake storage stall → unsynced audio never exceeds `MAX_UNSYNCED`, and
    the gap is flagged, never silently dropped;
  - each provider request through `IosTransport` → JSON, raw `audio/wav` and
    multipart bodies byte-identical to the desktop `Transport`'s;
  - an interruption gap → one continuous tape;
  - a kill mid-take → `Interrupted`.
- On a device (the only real evidence, per CLAUDE.md):
  - a 40-minute locked-screen take;
  - a phone call mid-take, then resume;
  - force-quit mid-take → relaunch → Re-Transcribe;
  - airplane mode → fail closed;
  - measured `sync_data` (`F_FULLFSYNC`) p95 and p99 per batch, and the peak
    unsynced count against `MAX_UNSYNCED`.

## Phasing

1. `target_vendor = "apple"` gate and the iOS type-check in CI (half a day).
2. `cantrip-ffi`, with `CantripSession` + push recorder + fake-port tests.
3. SwiftUI shell: record button, HUD, history list, Keychain key entry.
4. Background audio and interruption handling, then device soak tests.
5. Optional sync (iCloud plus folder layout) and desktop read-only import.

## Open questions

- Is a custom keyboard extension worth its review and memory limits, given
  that it would be the only real insert tier on iOS?
- Is group-committed `F_FULLFSYNC` with 100 ms buffers (crash loss ≤ 900 ms)
  sustainable on older devices, or should the buffer be 250 ms (≤ 2.25 s)?
- Should memos on iOS use the meeting pipeline (notes and summary) or stay
  long dictations?
