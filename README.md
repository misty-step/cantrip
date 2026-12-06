# Cantrip

Dictation and meeting notes for **macOS and Linux**. Press one shortcut and
speak; the text lands in the app you were using. Or start a meeting, and get a
Markdown note with a summary, decisions, actions and a timestamped transcript.
Dictation works locally without an API key.

[Website](https://cantrip.mistystep.io) · [Intent](intent/overview.md) ·
[Design](DESIGN.md) · [Architecture](ARCHITECTURE.md)

> **v2 status:** the dictation and meeting flows below have been verified on Linux X11
> (see [ARCHITECTURE.md › Verification boundaries](ARCHITECTURE.md#verification-boundaries)).
> The macOS build type-checks and its helpers are tested, but it has not yet run
> on a Mac. Published releases and the website's install guide still describe v1.

## Dictation engines and takes

Release executables include the verified Parakeet English STT model for offline
first launch. Development builds fetch it on first launch. Settings shows
installation progress, cloud credentials, model choices, and the permanent archive.

```sh
cantrip models status
cantrip models pull
cantrip doctor
cantrip settings
cantrip hud-preview
cantrip takes list
cantrip takes retranscribe path/to/take.wav --provider local
```

Re-Transcribe prints JSON and appends the attempt and post-processing ledgers beside
the WAV. For an external WAV it also saves a private archive copy. Doctor and
Test Engine use a packaged speech sample to check inference. Cloud checks send
that sample to configured providers.

## Use

- **Dictate.** Hold `Ctrl+Alt+Space` (`⌃⌥Space` on macOS) to talk and let go,
  or tap it to start and tap again to stop. Escape cancels delivery and keeps the recording.
- **Modes.** `Raw` (exactly what was heard), `Clean` (fixes punctuation,
  fillers, stutters, misheard vocabulary and self-corrections) and `Elevated`
  (crisp prose). Turn **Post-Processing** off and no text reaches a language
  model.
- **Delivery.** Text goes into the field you started in, or is copied, with
  the reason shown, when focus moved or the field can't be reached. Cantrip
  never types into whatever happens to be focused.
- **Meetings.** `Start meeting` records your microphone (`You`) and the
  system's audio (`Others`). The note is written under
  `cantrip-meeting/YYYY/MM/` in your Meeting folder, which Cantrip only ever
  adds files to.
- **Recovery.** Open Takes Archive and choose Re-Transcribe. The original audio and
  the history of transcription and post-processing attempts remain available.

## Build and run from source

Linux (Debian/Ubuntu package names):

```sh
sudo apt install curl build-essential pkg-config libdbus-1-dev pipewire-bin
cargo build --release
./target/release/cantrip            # tray app; `cantrip popover` opens the menu
cp contrib/linux/cantrip.desktop ~/.local/share/applications/   # launcher entry
```

On sessions without a tray (stock GNOME), the launcher entry opens the menu.
On native Wayland you can bind `cantrip toggle` as a compositor shortcut.

On an Apple Silicon Mac, build a local development bundle with
`scripts/package-macos --target aarch64-apple-darwin --ad-hoc`. Release signing and
notarization require the production signing identity and notary profile.

## Check

```sh
./scripts/check            # fmt, clippy (Linux + macOS type-check), all tests
DISPLAY=:0 cargo test -p cantrip -- --ignored --test-threads=1   # live desktop tests
cantrip e2e dictate <wav> --mode clean    # one real take over a recorded clip
```

The [audio-tape safety model](specs/cantrip_tape.qnt) specifies the capture and
recovery guarantees in Intent.

```sh
npx --yes @informalsystems/quint typecheck specs/cantrip_tape.qnt
npx --yes @informalsystems/quint test specs/cantrip_tape.qnt
npx --yes @informalsystems/quint run --max-samples=10000 --invariant=inv_safety specs/cantrip_tape.qnt
npx --yes @informalsystems/quint verify --max-steps=8 --invariant=inv_safety specs/cantrip_tape.qnt
```

## History

v1 (the local-first Parakeet dictation app, through 0.1.15) is preserved in
git history. [SPEC.md](SPEC.md), `docs/` and
`docs/decisions/` describe v1. Where they disagree with v2,
[Intent](intent/overview.md) defines the product.

MIT licensed.
