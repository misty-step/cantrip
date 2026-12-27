# Equal-Superadmin Multi-Device Cantrip Accounts (Mac, Linux/Omarchy, iPhone)

## Promises

1. Every connected Mac, Linux computer and iPhone can administer the same encrypted account, including joining and revoking peers.

## Why
PR #325 landed encrypted Cantrip Accounts for one Mac (`owner`) and one iPhone (`phone`), with the crypto/sync client implemented in Swift (`src/cantrip_account.swift` + `ios/Cantrip/Account/*.swift`) behind a 100-line Rust FFI shim. Phaedrus uses Cantrip daily across **Serenity (macOS)**, **Mirrodin (Omarchy Linux / Arch + Hyprland)**, and **iPhone**, and explicitly ruled:
> *"a cantrip account should not care what device you're on. all devices are equally superadmin."*

A Cantrip account must treat every enrolled device as a **first-class, equal superadmin peer** — sharing provider API credentials (Gemini, OpenRouter), completed transcripts, edited outputs, and on-demand recordings seamlessly across Linux, macOS, and iPhone with zero platform hierarchy.

## User Stories & Experience
1. **Device-agnostic, equal-superadmin accounts:**
   - Any device (Linux/Omarchy, macOS, or iPhone) can create a Cantrip account, enroll a new device via short-lived pairing code / fingerprint verification (CLI + GUI + QR), revoke any lost device, rotate/share provider API credentials, and manage account data.
   - Zero artificial `1 Mac + 1 iPhone` cap and zero "owner vs second-class peer" hierarchy.
2. **Seamless Linux / Omarchy (`mirrodin`) authentication & sharing:**
   - On Linux (`mirrodin`), both `cantrip account` CLI (`create`, `pair`, `approve`, `status`, `keys`, `sync`, `devices`, `revoke`, `leave`) and the Linux desktop UI let Phaedrus authenticate into his existing Cantrip account in under 30 seconds.
   - Provider API keys shared from Serenity (or Mirrodin) sync securely across all enrolled devices (using native OS secret storage: macOS/iOS Keychain, Linux Secret Service / local `0600` encrypted vault fallback on headless/minimal Wayland desktops like Omarchy) so dictating on `mirrodin` immediately uses shared Gemini / OpenRouter keys without manual copy-paste.
   - Completed transcripts, edited outputs, and on-demand original audio sync across all enrolled devices into each device's unified searchable library (read-only projections of remote originals; never re-ingested or re-transcribed automatically).

## Architecture & Security Invariants
- **One shared Rust E2EE crypto & sync core (zero split-brain crypto!):**
  - Consolidate account cryptography, per-device wrapped key envelopes, pairing handshake, credential vaulting, and sync protocol into **one shared Rust crate/module** compiled directly into the Linux binary AND exposed via clean C-FFI to macOS & iOS (replacing duplicated Swift crypto logic while keeping Apple SwiftUI views thin).
- **Per-device wrapped envelopes in `sync/worker.mjs` (`sync/api.mjs`):**
  - Generalize the Durable Object sync API from hardcoded `owner` + single `phone` slots to a clean **multi-device peer registry** (`devices[]` with per-device public keys, per-device wrapped account key envelopes, equal superadmin capability, explicit device revocation + key rotation, and clean migration/backwards compatibility for existing accounts).
- **End-to-end encryption & privacy preserved:**
  - Server sees only pseudonymous account/device IDs, ciphertext envelopes, sizes, and timing — NEVER plaintext transcripts, audio, or provider API keys.
  - Revoking a device removes its access token and wraps future secrets/updates for remaining active devices only.
  - All local functionality continues working offline if the sync server is unreachable or an account is removed.

## Acceptance Criteria
- Automated Rust + Worker (`sync/api.test.mjs`) tests verify:
  - Creating an account on Linux, pairing a second Linux/macOS/iOS peer via short-lived code + fingerprint confirmation, and verifying **both devices hold equal superadmin authority** (either can pair a 3rd device, share/update/revoke provider API keys, upload & read encrypted transcripts/outputs/audio, and revoke another device).
  - Revoked devices are immediately rejected and cannot read post-rotation envelopes; corrupt ciphertext and expired/reused pairing codes fail closed.
  - Linux `cantrip account` CLI works end-to-end against a local/disposable sync server with zero Xcode dependency on Boat Linux, while keeping Swift FFI bindings cleanly updated and compiling cleanly.
