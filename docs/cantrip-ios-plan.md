# Cantrip for iPhone

**Source preview, iOS 26+.** [Cantrip](../ios/Cantrip/project.yml) and its [optional keyboard](../ios/Cantrip/keyboard.yml) are separate targets from the [inherited Hex project](../ios/project.yml). There is no signed build or TestFlight download. The iPhone recording and keyboard flows still need device testing.

## Make a note

1. Open Cantrip, tap **Record** and allow microphone access. Watch the input name, clock and filaments. Two seconds of missing frames or very low peaks show **No sound detected**. A pause never cancels the recording.
2. Tap **Stop** to review the recording. Reopen a note to play it or share the WAV. A call or interrupted recording leaves an interrupted note when a file exists. Check where it ends and start a new note to continue.
3. Tap **Transcribe** to use [Apple Speech](https://developer.apple.com/documentation/speech/speechanalyzer) with the current locale. The language model may require a download. An unsupported device, missing language or failed transcription leaves the audio available. **Transcribe again** saves a new text version on success. If saving fails, copy the unsaved text immediately or free up space and tap **Retry save**. Unsaved text survives navigation in the current window but can be lost if iOS terminates the app.
4. Use **Copy text** to paste on this iPhone or the system share sheet for explicit delivery to another app. These actions work independently of the keyboard.

The app records directly into its sandbox under Application Support in a folder per take. The app requests a sync of bytes already written about every five seconds while running and when entering the background. A failed checkpoint stops capture and flags an interruption. Stop synchronizes the file, compares its duration to the recorder clock and reads the last frame before marking it complete. On reopening a compatible interrupted PCM WAV, the app can build a playable copy from complete samples on disk while leaving the original intact. A repair needs free space.

The active recording uses background audio and file protection that permits access after the first unlock since boot. iOS can still suspend or terminate execution. There is no five-second loss guarantee. A checkpoint cannot drain the recorder's internal buffers or restore a missing WAV header. Screen lock, route changes and calls need physical verification.

The archive is excluded from automatic backups. Notes remain on this phone until the app or its data is removed. Export important recordings and text separately. This preview has no per-note deletion, automatic sync, cleanup, cloud provider route or recovery of partial recognition work.

## Build the standalone app

Use Xcode 26+ with the iOS SDK and XcodeGen. From the repository root, generate the project and build for an installed simulator runtime.

```sh
cd ios/Cantrip
xcodegen generate
xcodebuild -project Cantrip.xcodeproj -scheme Cantrip -destination 'generic/platform=iOS Simulator' build
```

Open the generated project to choose a simulator or a physical iPhone and your own development team. The standalone app uses `io.mistystep.cantrip.mobile`. It has no external packages, upstream signing team, feedback service or App Group requirement. Use disposable test notes only.

## Optional insertion keyboard

Run `xcodegen generate --spec keyboard.yml` in the same directory. Open `CantripKeyboardDemo.xcodeproj`. The app and `io.mistystep.cantrip.mobile.keyboard` need a signing profile with the dedicated `group.io.mistystep.cantrip.mobile` App Group. This variant replaces the standalone app under the same identity. Never use a Hex App Group or provisioning profile.

Enable the keyboard under iPhone Settings and grant Full Access only to test the shared handoff. This keyboard uses shared storage, has no networking code and never opens the microphone. [Apple’s custom keyboard guide](https://developer.apple.com/library/archive/documentation/General/Conceptual/ExtensibilityPG/CustomKeyboard.html) describes the microphone and field restrictions.

Select a transcript in Cantrip, tap **Send to keyboard**, return to the editor, switch keyboards and tap **Insert** within two minutes. Tap **Refresh** if needed. The handoff contains only the chosen text, a random ID and its issue time. A later offer replaces it. Consumption removes it before asking the editor to insert, so extension restarts cannot repeat the command. Expired data is rejected and removed on next access. The system offers no insertion receipt. If insertion fails or the field excludes keyboards, use Copy in Cantrip. This is a deliberate one-shot insertion tool. Dictation still starts in the app.

## Evidence and remaining work

Run `./check.sh` from `ios/Cantrip` with Apple command-line tools. A child writes 45 minutes of synthetic PCM, checkpoints and exits without closing the WAV or fixing the header. The parent reopens the archive, checks the original, verifies the last complete sample in the playable copy and rejects a recording shorter than the clock reports. A separate interrupted Apple `AVAudioFile` writer exercises the native WAV layout.

A child enforces a one-byte file size limit to force a transcript write failure. The parent checks the old version and retries the save. This simulates a write error without filling the disk. The executable also tests empty results, silent and stalled input, and stale, duplicate and expired keyboard offers. These macOS checks never capture or play audio.

[Inspect the three recording states](../ios/Cantrip/Tests/CapturePanel.png). With the macOS 26.5 SDK selected, run `Tests/render.sh /tmp/Cantrip-panel.png` from `ios/Cantrip` to render the SwiftUI component on Mac Catalyst. The reference image uses synthetic meter values for idle, active and silent input.

Before claiming iPhone support, build both schemes with the iOS SDK. Exercise 5-, 15-, 45- and 90-minute takes on physical devices. Check the last words, storage pressure, screen lock, permission denial, force quit, Bluetooth changes, calls, unavailable model assets, keyboard eviction, restricted fields, Dynamic Type and VoiceOver. Test backup, deletion, upgrade, privacy labels and entitlements. Add Cantrip app icons and user-visible storage controls and verify recording checkpoints on device before a signed beta.

The [iPhone intent](../intent/ios.md) describes the goal. The [older interactive concept](../design/cantrip-gallery/iphone.html) illustrates additional recovery and editing ideas with simulated data.
