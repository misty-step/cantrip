---
name: cantrip
description: Operate, build, test and release Cantrip dictation on Mac, Linux and iPhone, or check its download site.
---

# Cantrip

- Desktop: build the Rust `cantrip` binary, not an upstream Hex package. Follow audio through `src/dictation/` into `src/cantrip/` for recognition, editing, validation and recovery. Settings live in `src/rune_ui/`; the recording indicator lives in `src/rune_hud/`.
- Website: edit `site/cantrip/`, not the inherited Hex Worker. Follow the OS by default; offer Light and Dark overrides. Check both appearances.
- iPhone: use the standalone `ios/Cantrip/` project. Internal TestFlight is a separate manual master dispatch (`cantrip-testflight.yml`): supply a new build number and explicitly enable upload. Confirm processing and tester access in App Store Connect per the [distribution guide](docs/cantrip-testflight.md).

## Inspect a desktop without starting it

Use `cantrip status --json` to check the listener. Exit 3 means the app is closed. The following commands also work while it’s closed.

- Find retained words with `cantrip history --since 7d --search "design review" --json`. Keep transcripts and vocabulary out of logs.
- Inspect spelling hints and omissions with `cantrip cloud vocabulary --json`. With the app open, `cantrip vocabulary list --json` includes corrections.
- Read permissions with `cantrip cloud access --json`. Preview text editing alone with `cantrip cloud access text --dry-run --json`. Other choices are `local`, `audio` and `both`. Apply a requested change by omitting `--dry-run`, then read it back. Permissions do not verify a provider. See [agent commands](docs/cantrip-agents.md).

## Preserve long takes

History is an index, not the archive. Keep the original WAV, raw text and checkpoints. Desktop stops at two hours; quiet cuts limit audio requests to four minutes. Keep ordered, independently recoverable editing sections: the f123dfc5 paired evaluation found that one request could be faster but lost reuse on failure. Retry editing from saved text. For audio recovery, `cantrip cloud transcribe /path/to/audio.wav --resume --postproc` writes separate results and may send uncached sections to providers.

## Check from the root

- Desktop: `cargo build --locked --bin cantrip`; `scripts/check cantrip` for focused tests, then `scripts/check` for formatting, code shape, Nix pins, Clippy and tests (install cargo-nextest). Use synthetic recordings.
- Site: `node site/scripts/cantrip.mjs` builds and checks `dist/cantrip-site/`.
- Mac with Xcode: `scripts/test-app-identity.sh` for desktop; `ios/Cantrip/check.sh` for iPhone.

## Ship the pair

Run `bash scripts/test-cantrip-release.sh` for offline guards, not signature proof. Advance Cargo.toml and Cargo.lock together with CHANGELOG.md and docs/releases/0.Y.Z.md. A version bump on reviewed master starts `.github/workflows/release.yml`. Keep Overmind on `publishes=merge`. Only the protected publish job creates a missing tag after verification. Builds and tests get no signing secrets. Protected signing handles Developer ID and notarization; GitHub attestations cover both archives and SHA256SUMS. Manual dispatch on master defaults to verification only.

Follow [release checks](docs/cantrip-releases.md). With publication enabled, verify the downloaded draft before it goes public. Check the published files against the signed checksums and workflow identity as in the versioned installation notes before promoting links. Neither a source tag nor a build artifact is a download. Desktop upgrades are manual; never point Cantrip at the Hex updater.

Cantrip uses its own v0 numbers; 3.x was the upstream Hex number and v0.2.0 is newer. After publication, run `bash scripts/promote-cantrip-downloads.sh` from the tagged commit. It verifies the public files, updates the README and site links and checks the site build. Review and commit the diff, then deploy per `site/README.md`. `--preview` shows the promoted pages without a published release; never commit or deploy that.
