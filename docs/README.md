# Cantrip documentation

[Download Cantrip](https://github.com/misty-step/cantrip/releases/latest) · [Try the demo](https://cantrip.mistystep.io/#demo) · [Compare apps](https://cantrip.mistystep.io/compare)

## Start here

| I want to… | Guide |
| --- | --- |
| Dictate into an app | [Install on Mac](cantrip-desktop.md#mac) · [Linux preview](cantrip-desktop.md#linux) · [First take](cantrip-desktop.md#first-take) |
| Paste a WAV or switch to text | [Recording shortcuts](cantrip-desktop.md#recording-shortcuts) |
| Choose where audio and text go | [Models](cantrip-desktop.md#choose-a-model) · [Cloud setup](../README.md#cloud-setup-and-commands) · [Offline backup](cantrip-desktop.md#offline-backup) |
| Fix an edit | [Retry from History](cantrip-desktop.md#when-cleanup-falls-back) · [Find the originals](../README.md#long-dictation-and-recovery) |
| Tune the editor | [Clean and Elevate prompts and reasoning](cantrip-desktop.md#customize-clean-and-elevate) (source build) |
| Record a conversation | [Meeting detection, recording and review](cantrip-meetings.md) |
| Automate setup | [Agent configuration](cantrip-agents.md) |
| Check a download or roll back | [Releases and checksums](cantrip-releases.md) |
| Pair a Mac and iPhone | [Encrypted account sync](cantrip-account.md) |
| Take notes on iPhone | [Build the iOS preview](cantrip-ios-plan.md) |
| Prepare an internal iPhone build | [TestFlight and device checks](cantrip-testflight.md) |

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

- [Voice-to-code benchmark](../eval/voice-to-code/README.md) covers repeatable tasks, blind review, delivery failures and paired results.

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
- [`specs/cantrip-v2-cohere-metal-feasibility.md`](specs/cantrip-v2-cohere-metal-feasibility.md): primary-source engineering feasibility brief for `cohere-metal`, `alignment_head` diarization, fricative-aware VAD, and Cantrip v2's zero-sprawl MCP/HUD architecture (paired with [`design/cantrip-v2-hud-studio/index.html`](../design/cantrip-v2-hud-studio/index.html)).
- [`specs/hex-words.md`](specs/hex-words.md): cross-platform `.hexwords` v1 vocabulary and word-replacement file spec.
- [`perf.md`](perf.md): strobe benchmark harness and isolated desktop benchmark cases.
- [`downloads.md`](downloads.md): `src/net` TLS, proxy resolution, resumable downloads, and public download URLs.
- [`releasing.md`](releasing.md): Release and Deploy workflows, security boundary (`.github/release/`), channels, and legacy feeds.
- [`plans/release-service.md`](plans/release-service.md): Anomaly release service target names, `install.json` receipt, and updater client rules.
- [`windows-signing.md`](windows-signing.md): Azure Artifact Signing and three-step Inno Setup engine signing for Smart App Control.
- [`test-builds.md`](test-builds.md): unsigned per-push `Hex Test` artifacts and isolated `hex-test` data root.

## Historical upstream releases

`releases/` contains versioned release notes (`docs/releases/<X.Y.Z>.md`) that build `/hex/changelog` and gate stable releases. Preserve published release notes as historical records.
