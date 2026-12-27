# Unified Account, Honest `v0` Signed Releases, Mirrodin Craft & `IDENTITY.md`

## Promises

1. Use Cantrip’s own release numbers and pass real WAV paste, signing and verification checks.
2. Share vocabulary, preferences, providers and opted-in takes across equal peers without sacrificing offline use.
3. Capture quiet and ordinary speech clearly on Linux with legible feedback in both appearances.
4. Keep the twelve-line identity statement accurate about audience, platforms, mark and attribution.

## Why
Cantrip is Misty Step's daily dictation and voice-note companion across **Serenity (macOS)**, **Mirrodin (Linux / Arch + Hyprland)**, and **iPhone (iOS)**. Today three real-world gaps block it from feeling like one finished, trustworthy product:
1. **Desktop releases are stuck behind a single macOS test failure and misleading upstream versioning.** GitHub Actions release run `50979648707` passed `linux`, `mac`, `check (ubuntu-24.04)`, and `5043/5044` macOS tests, but failed `check (macos-26)` Step 8 (`Run repository checks`, exit code 12) on `hex::bin/cantrip paste::macos::tests::audio_copy_exposes_one_real_wav_and_no_text_on_a_private_pasteboard` — panicking on all 3 retries at `src/paste/macos.rs:1399:18` (`Option::unwrap()` on `None` immediately after `restore_clipboard(&clipboard, &original).unwrap()`), skipping `sign-mac`, `attest`, `verify`, and `publish`. Meanwhile `Cargo.toml` and git tags still carry upstream-inherited `3.12.4` / `v3.12.4` instead of honest Cantrip `v0` SemVer.
2. **Account and cross-device sync still feel like "paired to my Mac" instead of one unified account.** Users should sign in once to an account that owns their credentials, providers, preferences, custom vocabulary, and all recordings/transcripts across equal peers.
3. **Mirrodin microphone sensitivity and Linux overlay craft need polish**, and the repo lacks a crisp 12-line canonical `IDENTITY.md` at the root.

## Pure-Outcome Promises

### 1. Reliable, Reproducible Signed Desktop Releases on Honest `v0` SemVer
- Diagnose and fix the root cause of the `audio_copy_exposes_one_real_wav_and_no_text_on_a_private_pasteboard` failure in `src/paste/macos.rs:1399` (never weaken, skip, or mask the assertion — fix the real clipboard restoration/verification bug or race).
- Adopt honest **`v0.x.y`** SemVer for Cantrip releases, package metadata, tags, auto-update checks, and website download references (preserving upstream Hex attribution and license without pretending Cantrip is `v3.x`).
- Ship reliable, reproducible signed desktop releases for **both macOS and Linux** so CI passes green through signing, attestation, verification, and publication — producing downloadable artifacts that match what `cantrip.mistystep.io` advertises.

### 2. True Unified Account & Cross-Device Sync (Zero Device-Pairing Hierarchy)
- Accounts own **credentials, provider configurations, user preferences, custom vocabulary, and all recordings/transcripts**.
- **iOS, macOS (Serenity), and Linux (Mirrodin)** operate as **equal first-class peers** with unified sync, search, and library navigation — **zero `"paired to my Mac"` device-pairing friction or owner-device hierarchy**.
- Custom vocabulary syncs across devices and accurately recognizes studio terms including **`"Supercortex"`**, **`"Overmind"`**, **`"Manaburn"`**, and **`"Misty Step"`** during transcription and cleanup.
- Existing privacy, E2EE, revocation, offline usability, and local-first safety guarantees remain intact: local dictation keeps working even when offline or signed out, and remote items never re-trigger local transcription or double-upload.

### 3. Mirrodin Microphone Sensitivity & Linux Overlay Craft (OS Light/Dark)
- Improve microphone sensitivity/gain handling on Linux / Mirrodin so normal speaking volume reliably captures crisp audio without clipping, silence dropouts, or requiring users to crank system mixer levels to extremes.
- Polish Linux dictation overlay visual craft so it feels deliberate, calm, and legible against both dark and light desktops, **defaulting to OS `prefers-color-scheme`, reacting live to system theme changes, and supporting full Light and Dark themes**.

### 4. Canonical 12-Line `IDENTITY.md`
- Add a crisp **12-line** canonical `IDENTITY.md` at repository root capturing Cantrip's essence, audience, platforms, brand/voice mark, and upstream attribution in plain English (keeping `intent/identity.md` intact as the detailed durable promise).

## Acceptance & Verification
- `audio_copy_exposes_one_real_wav_and_no_text_on_a_private_pasteboard` passes deterministically on macOS without retries or flakiness; the full release workflow succeeds through build, check, sign, attest, verify, and publish for macOS and Linux on `v0.x.y`.
- Automated tests prove account ownership of credentials, providers, preferences, custom vocabulary (`"Supercortex"`, `"Overmind"`, `"Manaburn"`, `"Misty Step"`), and recordings/transcripts across equal Linux/macOS/iOS peers — with unified sync/search/navigation and zero `"paired to my Mac"` wording or owner-only restrictions.
- Linux microphone gain/sensitivity tests verify clean dynamic-range handling for quiet and normal speech inputs, and visual inspection confirms the Linux overlay renders cleanly in both **OS Light and OS Dark** themes with live switching.
- Root `IDENTITY.md` exists and is exactly **12 lines** (concise, scannable, honest).
- Open a verified PR against `misty-step/cantrip` `master` (never weaken existing tests or leak secrets/certs), verified independently in fresh context with visual proof attached.
