# Cantrip releases

## Current desktop source · unreleased

The [source build](cantrip-desktop.md) targets macOS and Linux. The macOS bundle and upgrade path have been exercised on Apple silicon. Linux still needs testing on real X11 and Wayland desktops. The inherited Windows code and [iOS plan](cantrip-ios-plan.md) have no Cantrip package in this release line.

### What changes

- Assign separate recording shortcuts for a WAV attachment, raw transcript, Clean or Elevate. Audio file skips both providers. Copy a saved WAV from History or transcribe it later.
- Pick a local model or a cloud speech provider. Choose Raw, Clean or Elevate separately for the resulting text.
- Keep new intentional dictation recordings, original speech recognition and edits in a local archive by default. History is a separate recent index. Clearing History leaves the archive intact.
- Process long dictation in ordered sections. If editing fails, recover the basic result, retry from saved text or transcribe the audio again. The desktop recorder currently stops at two hours.
- Compare Speech and Cleanup side by side. Search compatible models from your configured providers. General highlights missing keys and an unassigned shortcut.
- Follow the [waves](https://cantrip.mistystep.io/#indicator) through recording, transcription and cleanup. They flatten and show **No audio** during sustained silence. Recording continues. On Mac, the mode and clock appear briefly on hands-free start and output changes. Hover over the waves to check again. A warm ripple signals WAV delivery. Reduce Motion keeps each shape still.
- Cantrip prepares [on-device backups](cantrip-desktop.md#offline-backup) for cloud speech and active editing. It can download local models and automatically start an installed Ollama runtime. Check General for readiness before disconnecting.
- Recognize equivalent spellings of model names. Ask the backup for a conservative edit if the first draft appears to change a number or reverse a decision. Keep rejected drafts in the private archive when enabled.
- Use the Cantrip app and the `cantrip` command. The cloud commands live under `cantrip cloud`.

Before changing versions, back up previous recordings and settings. The archive can import surviving recent History entries. Do not assume that older release data, credentials or models migrate automatically. See [recovery and removal](../README.md#long-dictation-and-recovery) and [verification limits](cantrip-verification.md).

## Published v0.1.15

The [release index](https://cantrip.mistystep.io/releases) and [GitHub release](https://github.com/misty-step/cantrip/releases/tag/v0.1.15) list both downloads. See the [Linux installation guide](https://github.com/misty-step/cantrip/blob/v0.1.15/docs/INSTALLATION.md) or the [Mac build manifest](https://github.com/misty-step/cantrip/releases/download/v0.1.15/cantrip-v0.1.15-aarch64-apple-darwin.manifest.json).

| Platform | Download | Verify against the release |
| --- | --- | --- |
| Apple silicon Mac | [ZIP](https://github.com/misty-step/cantrip/releases/download/v0.1.15/cantrip-v0.1.15-aarch64-apple-darwin.zip) | [Mac SHA256SUMS](https://github.com/misty-step/cantrip/releases/download/v0.1.15/cantrip-v0.1.15-aarch64-apple-darwin.SHA256SUMS) |
| Linux x86-64, Ubuntu 24.04 baseline | [tar.gz](https://github.com/misty-step/cantrip/releases/download/v0.1.15/cantrip-v0.1.15-x86_64-unknown-linux-gnu.tar.gz) | [SHA256SUMS](https://github.com/misty-step/cantrip/releases/download/v0.1.15/SHA256SUMS) |

These downloads use a different interface, storage layout and command set. [Browse all published versions](https://github.com/misty-step/cantrip/releases).

## Before publishing a new version

1. Choose a fresh tag for a verified commit. Record the minimum OS and CPU, archive migration behavior, disk usage, provider disclosures, known limits and rollback instructions.
2. Build the canonical `cantrip` target on each advertised OS. Verify the installed command, app identity, upgrade from a previous version and archive recovery. Exercise the [quality checks](../intent/quality.md) on real desktops. The [Build Cantrip workflow](../.github/workflows/build-cantrip.yml) creates development binaries. Public distribution requires separate packaging and verification.
3. Independently verify package hashes and provenance. Verify the macOS Developer ID signature, notarization and Gatekeeper acceptance on a clean Mac. Test the Linux archive from a clean account on X11 and Wayland.
4. Publish matching packages, versioned installation notes and checksums together. Preserve previous releases. Confirm each actual download before switching the website, GitHub description and README to the new version. Keep the inherited Hex distribution feeds separate.
