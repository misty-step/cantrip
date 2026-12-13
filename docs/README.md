# Cantrip documentation

## Using Cantrip

- [Install on macOS or build on Linux](cantrip-desktop.md) and make your first recording.
- [Choose cloud providers and editing modes](../README.md#cloud-setup-and-commands).
- [Recover a long take](../README.md#long-dictation-and-recovery), retry editing, back up the archive or remove saved copies.
- [Record a meeting](cantrip-meetings.md), choose when Cantrip offers to record and review the transcript.
- [Find a release](cantrip-releases.md) and distinguish published packages from current source.
- [Build the iPhone source preview](cantrip-ios-plan.md) for voice notes, on-device transcription and optional keyboard insertion.
- [See what has been tested](cantrip-verification.md).

For development, start with the [product contract](../PRODUCT.md), [desktop design](../DESIGN.md) and [public site preview](../site/README.md).

## Inherited platform and SDK references

Older guides describe upstream Hex clients, installation commands and release procedures. Use the Cantrip guides above for the fork’s executable, paths, storage behavior and downloads.

- [`windows.md`](windows.md): Windows x64 and ARM64 requirements, installation, and source builds.
- [`linux.md`](linux.md): Linux X11 and Wayland requirements, portals, and installation.
- [`nix.md`](nix.md): Nix flake packaging, development shell, and Home Manager autostart.
- [`../site/public/docs/transforms.md`](../site/public/docs/transforms.md): TypeScript transformation API (`~/.config/cantrip/hex.config.ts`).
- [`../site/public/docs/admin.md`](../site/public/docs/admin.md): macOS managed-preference feature locks (`anomaly.hex`).
- [`../ios/README.md`](../ios/README.md) & [`../android/README.md`](../android/README.md): build and test Hex Mobile on iOS and Android.
- [`../sdk/typescript/README.md`](../sdk/typescript/README.md): public `@kitlangton/hex` TypeScript transcription SDK.

## Engineering Reference & Contracts

- [Cantrip verification](cantrip-verification.md) records the tested recovery cases, remaining uncertainties and repeatable checks.
- [`../AGENTS.md`](../AGENTS.md): workflow, repo layout, cross-cutting invariants, and verification commands.
- [`../ROADMAP.md`](../ROADMAP.md): active validation gates, unshipped work, and deliberate deferrals.
- [`design-system.md`](design-system.md): Rune + `rune-kit` + OpenCode theme tokens, shared UI pieces, copy rules, and `--snap` scenes.
- [`cli.md`](cli.md): `hex` control CLI and `POST /control` protocol contract.
- [`transcript-cli.md`](transcript-cli.md): read-only `hex history` and `hex meetings` JSON contracts.
- [`streams.md`](streams.md): live `/streams` pushed-audio transcription contract.
- [`hex-annotation.md`](hex-annotation.md): `.hexannotation` v1 package format, legacy `.scrawl` discovery, and router boundaries.
- [`opencode-compatibility.md`](opencode-compatibility.md): OpenCode loopback service discovery (including Windows WSL) and HTTP generation contract.
- [`specs/local-transcription-service.md`](specs/local-transcription-service.md): embedded local transcription service protocol and host lifecycle guarantees.
- [`specs/hex-words.md`](specs/hex-words.md): cross-platform `.hexwords` v1 vocabulary and word-replacement file spec.
- [`perf.md`](perf.md): strobe benchmark harness and isolated desktop benchmark cases.
- [`downloads.md`](downloads.md): `src/net` TLS, proxy resolution, resumable downloads, and public download URLs.
- [`releasing.md`](releasing.md): Release and Deploy workflows, security boundary (`.github/release/`), channels, and legacy feeds.
- [`plans/release-service.md`](plans/release-service.md): Anomaly release service target names, `install.json` receipt, and updater client rules.
- [`windows-signing.md`](windows-signing.md): Azure Artifact Signing and three-step Inno Setup engine signing for Smart App Control.
- [`test-builds.md`](test-builds.md): unsigned per-push `Hex Test` artifacts and isolated `hex-test` data root.

## Historical upstream releases

`releases/` contains versioned release notes (`docs/releases/<X.Y.Z>.md`) that build `/hex/changelog` and gate stable releases. Preserve published release notes as historical records.
