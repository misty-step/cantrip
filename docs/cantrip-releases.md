# Cantrip releases

Cantrip is still pre-1.0. After v0.1.15, the fork inherited Hex’s 3.x numbers. Our own sequence resumed with the v0.2.0 source tag. Look for both desktop packages and the verification files on [GitHub Releases](https://github.com/misty-step/cantrip/releases) before installing. [Changelog](../CHANGELOG.md)

## Following master

Install a verified auto-update-capable release once. Earlier builds (including
0.3.0) cannot bootstrap this feed themselves. On Linux x86-64 use a user-owned
executable named `cantrip` in a private installation directory such as
`~/.local/bin`. On Apple silicon use the entire signed Cantrip.app in a writable
Applications folder. No administrator access is requested.

The desktop checks GitHub Latest after 10 seconds, every four hours and on
`cantrip update`. With the app closed the command installs without launching
anything. With the app open it queues a check; see `cantrip status` and the
app log for results. Only a higher stable v0 version is eligible. Errors
are logged and retried after 15 minutes. Set `CANTRIP_DISABLE_UPDATES=1` in
the launch environment to opt out or before restoring a previous verified
installation. Test, debug, explicitly local and package-managed builds do not
self-update. Do not enable the separate upstream Hex feed.

Trust rests on GitHub HTTPS and the protected release workflow. The client
checks all four SHA256SUMS entries against GitHub asset digests, the provenance
commit and a successful master workflow run whose publish job independently
records the SHA256SUMS digest. Missing receipts fail closed. Sigstore
attestations are verified by the publisher, not by a local CLI dependency.
The downloaded archive is checked before extraction. Mac updates also require
the same Developer ID team, bundle ID, version, notarization and Gatekeeper.
After active audio work drains, Cantrip closes admission, exchanges the files
or bundles on the same filesystem and schedules a relaunch after normal
shutdown. If scheduling fails the old installation is exchanged back.

## v0.3.0 · Choose an edit from the overlay

Click the recording overlay to choose Raw, Clean or Elevate. Saved vocabulary and settings can follow you between devices. See the [installation and rollback instructions](releases/0.3.0.md) before upgrading from [v3.8.2](#cantrip-v382). Mac and Linux upgrades are manual. The Mac build number increases from 30802 to 40300 even though the displayed major version drops. Cantrip leaves the inherited Hex update feed disabled by default.

### Why there was a gap in downloads

The v3.8.3 tag explicitly covered website and source changes only. Its Cargo version was still 3.8.2. The guarded Cantrip workflow replaced the inherited Hex workflow later. Manual dispatch on master kept the signing environment, tag and attestation tied to the same reviewed commit. It defaulted to verification only.

A separate publisher created [v3.8.3](https://github.com/misty-step/cantrip/releases/tag/v3.8.3) through [v3.8.9](https://github.com/misty-step/cantrip/releases/tag/v3.8.9) directly via the GitHub Releases API. It posted notes without uploading packages. The last six tags all point to Cargo version 0.2.0. None triggered the desktop workflow. Keep Overmind on `publishes=merge` so only the guarded workflow creates new desktop releases.

The [v0.2.0 run](https://github.com/misty-step/cantrip/actions/runs/51033949731) passed both builds, both test suites and the Linux candidate checks. [Signing](https://github.com/misty-step/cantrip/actions/runs/51033949731/job/157594114164) found a valid Developer ID Application certificate but no match for the configured team. The team setting was updated afterward. The next protected run checks the match before starting builds.

## v0.2.0 · One account, every device equal

One account holds your shared keys, provider choices, preferences, vocabulary and notes across Linux, Mac and iPhone. Quiet microphones record clearly on Linux, and the overlay follows the desktop’s light or dark theme. See [installation and rollback](releases/0.2.0.md). Only install from a [published release](https://github.com/misty-step/cantrip/releases) after checking signatures and checksums.

Technical changes: Mac clipboard restore uses one AppKit write on the handle its readers use. Restoring through a second Carbon reference left AppKit with a stale format list under load, which failed the v3.12.4 release check. Saved vocabulary gets its capitals in the shared step before delivery, so Raw and unedited takes match edited ones; `raw.txt` in the archive keeps the recognizer’s own text. Release tests start with the builds, and signing still waits for every check. The release guard accepts only 0.Y.Z from 0.2.0. The v3.12.x tags have no published packages.

## v3.12.4 · Mac signing repair

Same app as 3.12.2. See [installation and rollback](releases/3.12.4.md). Only install from a [published release](https://github.com/misty-step/cantrip/releases) after checking signatures and checksums.

Technical changes: signing skips the Developer ID G2 intermediate when the certificate export already includes it. The v3.12.3 tag has no published packages.

## v3.12.3 · Mac signing repair

Same app as 3.12.2, packaged so the Mac download can be signed. See [installation and rollback](releases/3.12.3.md). Only install from a [published release](https://github.com/misty-step/cantrip/releases) after checking signatures and checksums.

Technical changes: the signing job adds Apple's pinned Developer ID G2 intermediate to its temporary keychain and, if no identity matches, logs counts without names or certificate data. No app, settings or archive change. The v3.12.0, v3.12.1 and v3.12.2 tags have no published packages.

## v3.12.2 · Smoother volume on Mac

On Mac, playback lowers on time and eases back smoothly after dictation. See [installation and rollback](releases/3.12.2.md). Only install from a [published release](https://github.com/misty-step/cantrip/releases) after checking signatures and checksums.

Technical changes: both volume ramps wait on a kqueue timer marked critical, because macOS stretched 16 ms thread sleeps to about 55 ms. The Mac account bridge links only into desktop binaries, which fixes release test linking. No settings or archive change. The v3.12.0 and v3.12.1 tags have no published packages.

## v3.12.1 · Desktop packaging

Choose a recording indicator, customize editing prompts and retry edits without recording again. This patch fixes the macOS placement test call without changing the indicator. See [installation and rollback](releases/3.12.1.md). Only install from a [published release](https://github.com/misty-step/cantrip/releases) after checking signatures and checksums.

### How updates arrive

- **Linux:** manually replace the extracted executable with the verified Linux download.
- **Mac:** quit and replace the app in Applications with the verified, notarized Mac build.
- Neither desktop package automatically follows GitHub releases, so no update check compares 0.2.0 with 3.x. The inherited Anomaly updater is off by default (`Updater::start` in `src/updater.rs`). Automatic delivery needs a Cantrip feed and a verified installer on each OS, not the upstream switch.
- **iPhone:** [internal TestFlight](cantrip-testflight.md) can install eligible builds automatically when Automatic Updates is enabled. Uploading is manual: use Organizer or dispatch `cantrip-testflight.yml` on master with a fresh build number and upload enabled. Check processing and internal group access before checking the phone.

## v3.12.0 · Desktop packaging and website

Cantrip now draws its voice illustration at screen refresh, follows reduced motion and puts terms, privacy and contact together at the foot of the site. Long edits keep their recoverable sections: one cloud request could be faster, but a failed edit left no independently completed section to reuse.

The [desktop workflow](../.github/workflows/release.yml) packages Apple silicon and Linux x86-64 from a matching master tag, notarizes the Mac app and signs both downloads and their checksums. [Install and verify](releases/3.12.0.md) only after the packages appear in [GitHub Releases](https://github.com/misty-step/cantrip/releases). A source tag alone is not a download.

## v3.11.0 · Desktop source release

If your provider retires a model, Cantrip can try another compatible model without asking you to record again. General offers a one-click replacement. Adjust reasoning effort beside the cleanup model for Clean and Elevate, with separate choices for each.

Technical changes: discover audio and reasoning support from provider catalogs, use empty IDs for automatic selection, retry missing routes within the same provider and remember recent model-not-found responses across catalog refreshes. No archive or settings migration. Keep a copy of your previous configuration and binary for rollback. Packaged downloads remain v3.8.2.

## v3.10.0 · Desktop source release

Choose **Stipple** or **Matrix** in General → More settings → Dictation overlay. Preview either style without opening the microphone. The signal responds to speech, turns blue while Cantrip transcribes and flashes gold when done. Words, counts and timers stay out of the way. Problems that need attention appear separately.

The desktop GPU renderer replaces the old styles and live captions with two effects. The new `indicator_style` preference defaults to Stipple. No change to platform minimums, recording storage, provider access or mobile apps. For source builds, follow the [desktop guide](cantrip-desktop.md); keep a backup of settings and the previous executable for rollback. The [v3.9.0 account migration limits](#v390--private-account-service-and-source-beta) still apply. Packaged downloads remain v3.8.2.

## v3.9.0 · Private account service and source beta

Connect Linux, Mac and iPhone in any order. Each connected device can add or remove devices, share a provider key and find completed recordings from another device. Uploading notes and turning on cloud processing remain separate choices. See [Cantrip accounts](cantrip-account.md) before upgrading: older clients cannot sync after migration. Keep a second device connected and rotate exposed keys with the provider.

Technical changes: one Rust client and Apple C bridge, authenticated device grants, transactional revocation, per-device note namespaces and on-demand WAV retrieval. The service keeps v1 available for unmigrated accounts. After migration, keep a v2-compatible service and client when rolling back. The local archive is unchanged; shared notes use a separate encrypted cache, with additional disk space for downloaded WAVs. The account limit is 1 GB.

No change to the signed downloads or platform minimums. Use the existing [desktop](cantrip-desktop.md) or [iPhone](cantrip-ios-plan.md) build instructions for source testing. The packaged apps remain v3.8.2.

## v3.8.3 · Website and source only

[Privacy](https://cantrip.mistystep.io/privacy) and [Terms](https://cantrip.mistystep.io/terms) explain where recordings go and when providers can charge for requests. The Linux source build can start at login without a Background portal and explains cloud rate limits and denied access. The latest packaged apps remain v3.8.2.

Technical changes: use a graphical systemd user session or managed XDG entry when portal registration is unavailable. Keep refusals distinct, identify Cantrip in Linux logs and shortcuts, and report provider failures without response bodies. Stamp each site page with the health revision.

## Cantrip v3.8.2

[Mac ZIP](https://github.com/misty-step/cantrip/releases/download/v3.8.2/cantrip-v3.8.2-aarch64-apple-darwin.zip) · [Linux preview](https://github.com/misty-step/cantrip/releases/download/v3.8.2/cantrip-v3.8.2-x86_64-unknown-linux-gnu.tar.gz) · [Installation and rollback](https://github.com/misty-step/cantrip/releases/download/v3.8.2/INSTALL.md) · [Checksums](https://github.com/misty-step/cantrip/releases/download/v3.8.2/SHA256SUMS) · [Build provenance](https://github.com/misty-step/cantrip/releases/download/v3.8.2/provenance.json)

Clean and Elevate use the first complete edit. Removing a repeated word or changing how a number is written no longer triggers another model request. Review important details against the original in History. General separates cloud transcription from cloud editing. The archive and settings layout is unchanged from v3.8.1.

## Cantrip v3.8.1

[Release notes](https://github.com/misty-step/cantrip/releases/tag/v3.8.1) · [Checksums](https://github.com/misty-step/cantrip/releases/download/v3.8.1/SHA256SUMS) · [Build provenance](https://github.com/misty-step/cantrip/releases/download/v3.8.1/provenance.json)

This is our first packaged release based on Hex. The version follows the desktop app. Before switching from v0.1.x, quit Cantrip, keep the old executable and back up your settings and recordings. The storage layout changed. Keep your old files until you have verified your recordings.

- **[Mac ZIP](https://github.com/misty-step/cantrip/releases/download/v3.8.1/cantrip-v3.8.1-aarch64-apple-darwin.zip)** requires Apple silicon and macOS 15 or later. Unzip and drag Cantrip to Applications. The app is signed and notarized.
- **[Linux preview](https://github.com/misty-step/cantrip/releases/download/v3.8.1/cantrip-v3.8.1-x86_64-unknown-linux-gnu.tar.gz)** targets x86-64 with AVX2, Ubuntu 24.04 or compatible and Vulkan. Extract it and run `./cantrip`. We tested startup and status on virtual X11 and Wayland desktops. Physical microphone capture and paste still need testing.

[Installation and verification steps](https://github.com/misty-step/cantrip/releases/download/v3.8.1/INSTALL.md). To roll back, quit Cantrip and restore the previous app or executable and its matching backup. Save any new recordings separately. Uninstalling leaves your recordings on the device.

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

## Previous release v0.1.15

The [GitHub release](https://github.com/misty-step/cantrip/releases/tag/v0.1.15) lists both downloads. See the [Linux installation guide](https://github.com/misty-step/cantrip/blob/v0.1.15/docs/INSTALLATION.md) or the [Mac build manifest](https://github.com/misty-step/cantrip/releases/download/v0.1.15/cantrip-v0.1.15-aarch64-apple-darwin.manifest.json).

| Platform | Download | Verify against the release |
| --- | --- | --- |
| Apple silicon Mac | [ZIP](https://github.com/misty-step/cantrip/releases/download/v0.1.15/cantrip-v0.1.15-aarch64-apple-darwin.zip) | [Mac SHA256SUMS](https://github.com/misty-step/cantrip/releases/download/v0.1.15/cantrip-v0.1.15-aarch64-apple-darwin.SHA256SUMS) |
| Linux x86-64, Ubuntu 24.04 baseline | [tar.gz](https://github.com/misty-step/cantrip/releases/download/v0.1.15/cantrip-v0.1.15-x86_64-unknown-linux-gnu.tar.gz) | [SHA256SUMS](https://github.com/misty-step/cantrip/releases/download/v0.1.15/SHA256SUMS) |

These downloads use a different interface, storage layout and command set. [Browse all published versions](https://github.com/misty-step/cantrip/releases).

## Desktop release procedure

Use the [Cantrip workflow](../.github/workflows/release.yml), not the inherited Hex release service. Only a maintainer may authorize publication. Protect the GitHub Actions environment `cantrip-release` with required reviewers and **master only**. Configure these environment secrets before requesting a release.

| Name | Value |
| --- | --- |
| `CANTRIP_TEAM` | Apple Developer team ID |
| `CANTRIP_DEVELOPER_ID_P12` | Base64 of the password-protected Developer ID Application certificate and private key |
| `CANTRIP_DEVELOPER_ID_PASSWORD` | Password for that export |
| `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_PRIVATE_KEY` | Notarization team API key ID, issuer and multiline private key (.p8) |

No stored Linux key is needed. GitHub signs provenance for each archive, installation notes, provenance file and checksum manifest using the workflow identity. Allow GitHub Actions attestations and release writes. Do not reuse the upstream signing key or its updater feed.

1. Each push to master requests a verified pair. The root Cargo version is a floor. The planner advances the latest immutable v0 patch for a new head and stamps the binaries and Mac bundle with `HEX_VERSION`. Automatic patches use the reviewed master installation notes. For a new series, advance Cargo and the lockfile together above published versions, update CHANGELOG.md and add matching docs/releases/0.Y.Z.md.
2. Keep the environment guards and approve the requests. To rehearse, dispatch **Release Cantrip desktop** from master with publish off. It verifies the pair through Gatekeeper without creating a tag or release.
3. After verification, the publish job creates the matching tag at the exact master commit or checks an existing tag there. It uploads six files to a new draft, downloads and verifies them, rechecks master, the tag and all six server digests, then marks the release Latest. Never create an empty release to start the workflow.
4. If signing stops, check the approved Developer ID team, certificate and notarization credentials in `cantrip-release`. Keep the team check enabled. If no draft or release exists and the tag is absent or matches master, dispatch on master with publish enabled to retry. If master moved past an already tagged commit, use a fresh version. Inspect any held draft before proceeding. Never move a tag or replace published assets.
5. From a clean checkout of the released commit, run `bash scripts/promote-cantrip-downloads.sh`. It checks the public files and attestations before updating README and website download links. Review the changes and follow the [site deployment guide](../site/README.md#cantrip-deployment).

## Before publishing a new version

1. Choose a fresh tag for a verified commit. Record the minimum OS and CPU, archive migration behavior, disk usage, provider disclosures, known limits and rollback instructions.
2. Build the canonical `cantrip` target on each advertised OS. Verify the installed command, app identity, upgrade from a previous version and archive recovery. Exercise the [quality checks](../intent/quality.md) on real desktops. The [Build Cantrip workflow](../.github/workflows/build-cantrip.yml) is for development only.
3. Independently verify package hashes and provenance. Verify the macOS Developer ID signature, notarization and Gatekeeper acceptance on a clean Mac. The publish job performs the clean [Mac package check](../.github/workflows/verify-cantrip-mac.yml) on the downloaded draft ZIP. The standalone check remains available for a held draft. Test the Linux archive from a clean account on X11 and Wayland.
4. Publish matching packages, versioned installation notes and checksums together. Preserve previous releases. Confirm each actual download before switching the website, GitHub description and README to the new version. Keep the inherited Hex distribution feeds separate.
