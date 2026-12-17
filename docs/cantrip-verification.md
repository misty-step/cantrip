# Cantrip verification

The wording checks and repair attempts described below reflect v3.8.1. For current builds, [check request preservation and editing quality](../intent/integrity.md#verification) and that a failed request leaves the original available.

## Desktop API keys

Run `scripts/check api_key paper_settings desktop::i18n::`. Compare the [light](../tests/golden/rune-cantrip-api-keys-light.png) and [dark](../tests/golden/rune-cantrip-api-keys-dark.png) fixtures. Open the panel from the [missing-key warning](../tests/golden/rune-cantrip-setup-required-light.png) and with [both cloud switches off](../tests/golden/rune-cantrip-local-dark.png). Confirm that closing the panel leaves both switches unchanged.

The fixture never opens a provider page or reads a real clipboard. To test persistence separately, use a disposable OS account and synthetic key-shaped input. Check that a wrong-provider paste leaves the previous credential intact. Save, replace and restart with both cloud switches off. Check for **Key found** and confirm no key value appears in the UI, exported settings or diagnostics. Test an environment override separately. The panel should name the variable and offer no replacement button for its provider.

## Manaburn visual checks

Compare [setup](../tests/golden/rune-cantrip-onboarding-light.png), [permissions](../tests/golden/rune-cantrip-permissions-dark.png) and [ready](../tests/golden/rune-cantrip-ready-light.png). The disclosure must remain below the download and inside the window when setup is replayed. Check at 860 × 560, 980 × 760 and 980 × 1400. The circular meter and the finished mark should match the installed icon.

Check [General](../tests/golden/rune-cantrip-settings-dark.png), [History](../tests/golden/rune-cantrip-history-fallback-light.png) and [Meetings](../tests/golden/rune-cantrip-meetings-dark.png) with keyboard navigation and reduced motion. The selected editing style keeps its label still. Switching pages should stop the background waveform clock. Compare the two inks with the [iPhone states](../ios/Cantrip/Tests/CapturePanel.png) and the website’s interactive field.

Run `scripts/check rune_ui::accessibility_tests rune_ui::cantrip_theme rune_ui::manaburn_fonts rune_ui::live_text rune_ui::onboarding_kit rune_hud::` for control behavior, font selection, shared colors, animation and transitions. See [the site guide](../site/README.md) for browser checks and [DESIGN.md](../DESIGN.md) for asset generation.

## Meeting controls

Use a synthetic call for these checks. Run the desktop snapshot command with `cantrip-meetings-setup`, `cantrip-meetings-empty`, `cantrip-meetings-live` and `cantrip-meetings` at 980 × 760 and 860 × 560. Check both appearances. The cloud notice must be readable before opt-in. Starting from an empty library should leave only one pending action. Reviewing an older transcript keeps the live clock and Stop action available.

```sh
frames=$(mktemp -d)
HEX_CAPSULE_SNAPS="$frames" scripts/check meeting_capsules::tests::capsule_
```

Compare the [recording offer](../tests/golden/rune-cantrip-call-offer-light.png) and [end of call](../tests/golden/rune-cantrip-call-ended-dark.png) with the full surfaces. Check the framed [live signal](../tests/golden/rune-cantrip-call-recording-rest-dark.png), [controls](../tests/golden/rune-cantrip-call-recording-open-dark.png), [discard confirmation](../tests/golden/rune-cantrip-call-recording-discard-dark.png) and [finished meeting](../tests/golden/rune-cantrip-call-ready-dark.png). The recording panel stays dark over both backgrounds. Verify that the dots and fixed-width clock stay clear of the controls and that Record has sufficient contrast in both appearances.

## Progress on long recordings

The Stipple indicator pairs an italic Instrument Serif label with Plex Mono figures. Check that the stage sits 21 points below the left tip and the part range sits above the right. After five seconds the timer appears 21 points below the right tip. The range stays put. The stream must keep its width and position.

Compare [Transcribing in dark mode](../tests/golden/rune-cantrip-parts-transcribing-dark.png) and [light mode](../tests/golden/rune-cantrip-parts-transcribing-light.png), then [Editing in dark mode](../tests/golden/rune-cantrip-parts-editing-dark.png) and [light mode](../tests/golden/rune-cantrip-parts-editing-light.png). The range identifies work in flight. For example, 10–12/12 means the last three requests are running.

Run `scripts/check rune_hud:: dictation::indicator::` to cover concurrent jobs, completion, output changes and reduced motion. Render the synthetic frames on a Mac with the cargo-test fallback to `scripts/check`. With nextest, replace `--ignored` with `--run-ignored only`.

```sh
frames=$(mktemp -d)
CANTRIP_HUD_CLOCKS=1 CANTRIP_HUD_PARTS=1 HEX_HUD_FRAMES="$frames/dark" scripts/check --ignored rune_hud_frames
CANTRIP_HUD_CLOCKS=1 CANTRIP_HUD_PARTS=1 HEX_HUD_FRAMES="$frames/light" HEX_HUD_THEME=light \
  HEX_HUD_REDUCE_MOTION=1 HEX_HUD_BUFFERS=1 scripts/check --ignored rune_hud_frames
```

Check the [mode selector in dark](../tests/golden/rune-cantrip-hud-mode-dark.png) and [light](../tests/golden/rune-cantrip-hud-mode-light.png) at frame 0006. The clock should reach 59:59 without shifting the mode. Inspect frame 0011 for the first batch. Use 0012 for the transcription golden with a double-digit range and 0013 for the editing golden with its final part and clock. Frame 0014 must clear the count. At frame 0018 inspect [failure in dark](../tests/golden/rune-cantrip-hud-error-dark.png) and [light](../tests/golden/rune-cantrip-hud-error-light.png). Confirm the grains stay clear of the cross and text. Compare the central 24-point strip in frames 0006 and 0019, then 0013 and 0020. Removing the captions must leave those pixels unchanged. Repeat with `HEX_HUD_EARS=1` to check the entire signal below the Mac camera. The notch setting changes Wisp’s placement. Classic and Liquid Glass keep the separate progress notice.

## Prompts and reasoning

Run `scripts/check cantrip::config cantrip::postproc prompt_editor desktop::i18n::` for the settings writer, provider payloads, native editing interactions and translations. Use the [dark](../tests/golden/rune-cantrip-prompts-dark.png) and [light](../tests/golden/rune-cantrip-prompts-light.png) fixtures as visual references.

Use the headless `cantrip-advanced` scene at 980 × 760 and 860 × 560. Change a prompt, choose a reasoning level, switch tabs and come back. Save and reopen. Check that the text and level survived and that the active dictation style stayed put. A second pass with Cancel should leave both saved prompts intact. The headless scenes keep changes in memory. The configuration tests exercise separate temporary files.

## December 12, 2026 · v3.8.1 packages

The [desktop build](https://github.com/misty-step/cantrip/actions/runs/49050713001) produced the executables for [v3.8.1](https://github.com/misty-step/cantrip/releases/tag/v3.8.1). The CI artifact digests matched before packaging. Apple accepted the Mac app for notarization. A [fresh Mac runner](https://github.com/misty-step/cantrip/actions/runs/49057229015) verified the uploaded ZIP digest, app identity, ticket, signature and Gatekeeper assessment. The Linux preview launched and answered status checks on Xvfb and Weston under a fresh Ubuntu 24.04 account. Live Linux dictation and paste on hardware were outside these checks.

Both extracted CLIs reported 3.8.1 and passed the isolated access and archive tests. The synthetic recording covered 45 minutes plus seven frames, including an invalid checkpoint. Downloads on Mac and Linux matched the [published hashes](https://github.com/misty-step/cantrip/releases/download/v3.8.1/SHA256SUMS).

## December 12, 2026 · Mac and iPhone source preview

The full Mac check passed with 5,025 tests passing and 44 ignored. The hardware encoder test now uses a scrolling page with a changing column because motion compensation kept the old fixture below its required uncapped load. The original H.264 and HEVC ceilings and assertions both remain in force.

The signed bundle passed the identity checks. The installer verified idle state and retained the prior application for rollback. The installed executable matched the tested build byte for byte, the CLI resolved to the new executable and the listener reported Enabled with no pending capture jobs.

The default indicator reports [no audio](../tests/golden/rune-cantrip-no-audio-dark.png) after two seconds of missing input. After sound has arrived, six seconds of quiet produce the same warning. A [light, reduced-motion render](../tests/golden/rune-cantrip-no-audio-light.png) keeps the timer and text visible. The Mac GPU rendered three 804-frame sequences using synthetic levels, including loss and return of signal. Run a separate sequence for each directory.

```sh
frames=$(mktemp -d)
CANTRIP_HUD_SILENCE=1 HEX_HUD_FRAMES="$frames" scripts/check rune_hud_frames --ignored
```

That invocation uses the cargo-test fallback. With nextest use `scripts/check --run-ignored only rune_hud_frames`. Inspect frame 153 for the warning and frame 291 for resumed signal. For the alternate theme set `HEX_HUD_THEME=light HEX_HUD_REDUCE_MOTION=1`. Omit `CANTRIP_HUD_SILENCE` for the ordinary recording clip.

General was exercised at 860 × 560 and 980 × 760 with [local processing](../tests/golden/rune-cantrip-local-dark.png), [both permissions](../tests/golden/rune-cantrip-settings-light.png) and [missing credentials](../tests/golden/rune-cantrip-setup-required-dark.png). These renders use the debug binary because the packaged version omits Rune tooling. The signed binary exercised permissions, scoped model changes, vocabulary, a 45-minute offline archive replay and meeting transcript queries with isolated profiles.

```sh
app=target/app/Cantrip.app/Contents/MacOS/Cantrip
python3 scripts/check-cantrip-access.py "$app"
python3 scripts/check-cantrip-archive.py "$app"
ios/Cantrip/check.sh
```

Meeting tests cover opting in, detection, stopping safely and an empty transcript retaining its recording. The iPhone storage check recovers the last complete sample of a synthetic 45-minute WAV after process termination and exercises failed saves and one-time text handoff. See the [SwiftUI preview](../ios/Cantrip/Tests/CapturePanel.png). Live microphones, real calls, network failures against paid services and physical iPhone behavior need separate checks.

## December 11, 2026 · macOS · local build 3.8.1

The [intents](../PRODUCT.md) describe the product a replacement must deliver. These observations cover the first desktop implementation of the long-dictation and recovery requirements. No clean-room rebuild has been performed.

| Area | What was checked | What remains open |
| --- | --- | --- |
| Capture | Synthetic input at the two-hour boundary auto-finishes once. A 250 ms canceled recording at 48 kHz retains its resampled tail. An interrupted writer leaves a readable prefix. | The recorder stops at two hours. Automatic linked continuation across that limit remains open. A sudden shutdown can lose unsynced audio. |
| Archive | History eviction leaves the archived WAV and text intact. A blocked import suspends eviction. A macOS upgrade preserved every existing History recording checksum and original and final text byte. | Test sustained storage pressure, device loss and power interruption on real hardware. Independent backups are still necessary. |
| Recognition | With cloud requests disabled, 2,704.6 seconds of synthetic English produced 12 local sections and 8,344 recognized words. The ending marker survived. Replay from checkpoints after hiding the model returned identical text. A separate 45-minute fixture plus seven frames tests exact boundaries and damage to a middle section. | Repeated synthetic speech checks ordering and recovery. It does not establish accuracy on natural speech, difficult audio or other languages. |
| Editing | A synthetic hour of text retains its order and final section through a failed request. Tests exercise outage, fallback, truncation, number changes, stale checkpoints and preservation of raw recognition on retry. | Measure live service latency and rate limits. A model can change meaning in ways that local validation misses. |
| Desktop | Native light and dark fixtures cover Paper Radio, both model pickers, setup, recovery, advanced settings, onboarding, Meetings and History. An 860 × 560 interaction test exercises the model and mode controls, disclosure and navigation. | Check the complete keyboard and screen-reader journey, scaling, language lengths and devices on all target platforms. |
| Upgrade | Signature, team, executable, CLI link, running listener, microphone, Accessibility and model readiness passed on macOS. A simulated launch error restored the old bundle and link. | Windows and Linux builds and real upgrades remain unverified. The local build has automatic updates disabled. |

## Settings and cleanup

The [native General pane](../tests/golden/rune-cantrip-settings-dark.png) uses the Manaburn Currents treatment. Check [missing setup](../tests/golden/rune-cantrip-setup-required-dark.png) and [recovery](../tests/golden/rune-cantrip-settings-recovery-light.png) separately. The [print room](../design/cantrip-gallery/prints.html) and [first gallery](../design/cantrip-gallery/index.html) preserve earlier experiments.

The debug build reproduced all 24 light and dark Cantrip desktop reference images byte for byte. Both model fields were exercised at 860 × 560, including provider filters, multi-word search, refresh, dismissal and the Raw state. The signed release omits Rune snapshot tooling. The installed window showed Ready and Offline backup ready after upgrade. Opening both pickers returned the expected counts and active models. Closing them preserved both selections.

Tests cover model choice, preservation of existing configuration, equivalent model name spellings, rejection of altered numbers, private rejected drafts and continued editing after a batch of rejected edits. Simulated backup requests verify that lost negations and changed numbers produce distinct instructions. An unsafe cloud edit leaves the original available to the next editor. The precise edit that triggered the old numeric warning cannot be reconstructed from a version that discarded both candidates.

## Provider discovery

An authenticated, read-only catalog request succeeded for Gemini and OpenRouter on this Mac. It returned 22 speech and 20 cleanup candidates for Gemini, and 45 speech and 370 cleanup candidates for OpenRouter. These counts vary by account and date. They do not establish inference access, quota or generation quality. With `CANTRIP_OFFLINE=1` both providers reported Offline. Fixtures cover rejected keys, malformed metadata, duplicate IDs, pagination, stale replies, task compatibility and separate selections for Clean and Elevate.

## Floating indicator

Use the [native render command](design-system.md#verification) to reproduce the [motion clip](../design/cantrip-gallery/cantrip-hud.mp4) on Mac. The fixture supplies synthetic levels for 804 frames at 60 frames per second. Set `HEX_HUD_EARS=1` for the clip and its dark goldens to place the stream below a simulated camera cutout.

Compare frame 110 with [recording](../tests/golden/rune-cantrip-recording-dark.png), 401 with [transcription](../tests/golden/rune-cantrip-transcribing-dark.png), 492 with [cleanup](../tests/golden/rune-cantrip-processing-dark.png), 542 with [success](../tests/golden/rune-cantrip-success-dark.png) and 727 with [WAV delivery](../tests/golden/rune-cantrip-saving-dark.png).

The first take switches from Audio to Clean at 2.5 seconds. Check that amber and red give way to fine pearl and blue threads. A simulated hover from 4.6 to 5.4 seconds reveals the mode and chevron below the left tip and the elapsed time below the right. Watch both ends through each reveal and fade. Neither end should move to make room for text.

At frame 444, cool transcription strands give way to faster, warm editing highlights. Saving a WAV sends an amber wave along the same path. Grains travel left to right through each change. Watch the final glint pass through the strands and dissipate after both deliveries. Check that no symbol interrupts the stream.

Repeat with `HEX_HUD_THEME=light HEX_HUD_REDUCE_MOTION=1` and default placement. Compare frame 534 with the [stationary gold finish](../tests/golden/rune-cantrip-success-light.png). It must appear immediately even though the animation clock is stopped. Use `CANTRIP_HUD_SCALE=1` to check the same sequence at one pixel per point.

A second run rendered 21 samples over a light editor with Reduce Motion and the alternate buffer path. At 45 minutes the caption was hidden. On simulated hover the next frame showed Raw and 45:01. Transcribing, Editing and Saving appeared immediately at their respective stages. After six seconds the WAV showed Saving with 00:06. The final failed job showed a cross and Error between broken trails.

Run `swift scripts/generate-readout.swift` on macOS after changing the fixed captions. Commit the updated coverage map in `assets/icons/`. Render notice samples with `HEX_LIVE_TEXT_SNAPS=/tmp/cantrip-notices scripts/check --ignored live_text::tests::snapshots` after creating that directory. Compare the [meter](../tests/golden/rune-cantrip-notice-progress-dark.png), [copy notice](../tests/golden/rune-cantrip-notice-info-dark.png) and [warning](../tests/golden/rune-cantrip-notice-failure-light.png) with their counterparts in the other theme.

Check hover, click-through outside the hands-free mode label, elapsed time, duplicate output events, overlapping jobs and completion without reverting to a previous shape. A held recording should reveal its clock without a chevron. Check that silence removes the mode control and leaves the warning and timer visible. The native Settings renderer also exercised [recording](../tests/golden/rune-cantrip-settings-recording-light.png) and [processing](../tests/golden/rune-cantrip-settings-transcribing-dark.png). These checks used fixtures. Physical pointer movement, a live microphone and the Windows and Linux compositors still need a visual check.

During the local upgrade, macOS returned launch error −600 on the first attempt. The installer restored the earlier app and its listener. The second attempt succeeded. The installed executable matched the signed build, the listener was enabled, and existing audio, original text, final text and archive checksums were unchanged.

```sh
./scripts/check rune_hud dictation::indicator rune_ui::onboarding_kit rune_ui::accessibility_tests::cantrip cantrip::offline
frames=$(mktemp -d)
HEX_HUD_TUNING='{"placement":"notch"}' HEX_HUD_FRAMES="$frames/notch" ./scripts/check --ignored rune_hud_frames
HEX_HUD_SCREEN=studio HEX_HUD_THEME=light HEX_HUD_BACKGROUND=editor HEX_HUD_BUFFERS=1 \
  CANTRIP_HUD_CLOCKS=1 HEX_HUD_REDUCE_MOTION=1 HEX_HUD_FRAMES="$frames/editor" ./scripts/check --ignored rune_hud_frames
```

## Repeat the checks

Use a checkout with dependencies installed. The filtered Rust suite passed 705 tests covering the app and the shared background process lifecycle. It skipped two live OpenCode tests, five model-specific checks and a frame exporter. The exporter ran separately for the three indicator checks above. Four separate installer checks passed. These exercises use synthetic inputs without opening a microphone or sending speech or text to a provider.

```sh
./scripts/check cantrip desktop::background_process personal_commands::process \
  failed_transform hands_free_capture_caps the_packaged_executable \
  only_app_launches control::cli agent_install desktop::onboarding app_paths \
  history::versions history::tests desktop::i18n transcription::custom_models \
  history::recordings transcription::service dictation::cleanup dictation::processor history::worker_tests \
  desktop::permission_guide dictation::tests rune_hud:: rune_ui::accessibility_tests rune_ui::picker dictation::indicator \
  parity_tests every_persisted_setting_has_a_cli_key
cargo clippy --locked --offline --bin cantrip -- -D warnings
python3 scripts/test-activate-cantrip.py
./scripts/install-cantrip.sh --build-only
codesign --verify --deep --strict target/app/Cantrip.app
python3 scripts/check-cantrip-archive.py target/app/Cantrip.app/Contents/MacOS/Cantrip
```

The archive check creates a temporary profile and independent version-one checkpoints. It selects a local provider and disables generative cleanup. A cache miss must fail locally. The fixture tests ordered recovery and compatibility with existing files. It measures neither recognition quality nor network performance.

## Exercise installed models on macOS

Use [offline preparation](cantrip-desktop.md#offline-backup) first. The first command may download weights. The second uses a temporary profile with cloud requests and automatic downloads disabled. It synthesizes audio directly to a file, exercises both cloud selections through local recovery, verifies owner-only checkpoints and checks replay with the speech model hidden. The optional `--editor` flag requires a working local generative model for Clean and Elevate. Omit it to run only the long speech test.

```sh
target/app/Cantrip.app/Contents/MacOS/Cantrip cloud prepare-offline --language en
python3 scripts/check-cantrip-offline.py target/app/Cantrip.app/Contents/MacOS/Cantrip --editor
```

Repeated offline runs exposed a resource leak when a private Ollama server stopped before its inference workers. The test supplies a separate loopback listener, checks that Cantrip never connects to it and checks for surviving processes in each private group. A separate regression test covers a helper that launches a child. Exercise runtime installation, large model downloads, storage pressure and crash recovery independently before shipping.

In the offline test, OpenRouter Audio recovered through local recognition. Clean and Elevate ran through Ollama and preserved both the count and the negative instruction. An earlier Elevate attempt paraphrased “do not delete” as “refrain from deleting.” The local validator rejected that paraphrase. A bounded retry now asks for a literal edit from the original. The repeated check passed with the inherited listener untouched and no private workers left behind.

With Ollama weights hidden and Apple Intelligence unavailable, Cleanup v3 handled an English sentence locally. Preparation correctly reported incomplete support for Elevate. With all editor weights hidden, basic cleanup retained the original number and negation. Actual Apple Intelligence generation, an empty-catalog Ollama download and non-English model accuracy remain unverified.

In a separate stress test with generative weights hidden, 8,645 words of synthetic English produced 12 sections. The debug build used Cleanup v3 on 11 and basic cleanup on one. The signed build used Cleanup v3 on all 12. Both kept the 720 consecutive numbers in order, 720 negative instructions and the unique closing marker. On a Mac with Cleanup v3 installed and Apple Intelligence unavailable, repeat with `python3 scripts/check-cantrip-offline.py target/app/Cantrip.app/Contents/MacOS/Cantrip --minutes 1 --structural`.

Before release, repeat the [quality exercise](../intent/quality.md) with the target platform and provider combination. Preserve only aggregate timings and synthetic examples as evidence. Compare rebuilt behavior against the [visual specification](../DESIGN.md), [General](../tests/golden/rune-cantrip-settings-dark.png) and [History recovery](../tests/golden/rune-cantrip-history-fallback-dark.png).
