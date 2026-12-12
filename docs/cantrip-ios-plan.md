# Cantrip for iPhone

[Try the interactive iPhone concept](../design/cantrip-gallery/iphone.html) to simulate an interruption, offline recovery, cleanup and sharing. It uses sample text and never opens the microphone or contacts a service.

**Planned.** There is no Cantrip iOS package or TestFlight build here. The first useful version should let you dictate a 45-minute brief, lock your phone, recover after a call and share the finished text. It should work without enabling a keyboard extension.

## What we can reuse

The [iOS project](../ios/project.yml) targets iOS 18 and contains the upstream Hex app, keyboard, Live Activity, widgets and tests. Its [speech pipeline](../ios/docs/dictation.md) supports Apple Speech on iOS 26+, English FluidAudio Parakeet on compatible devices and an older on-device speech path. Availability depends on hardware, installed assets and locale. The app already coordinates a recording session with the keyboard.

Two assumptions must change. The upstream recorder removes temporary audio after completion, cancellation or failure. Cantrip needs a durable recording before recognition starts. The upstream keyboard also has an iOS 26 WebKit capture path. Apple's [custom keyboard guide](https://developer.apple.com/library/archive/documentation/General/Conceptual/ExtensibilityPG/CustomKeyboard.html) describes the lack of direct microphone access. Full Access alone cannot guarantee recording. Keep the containing app responsible for capture.

## First release

1. **Establish a separate identity.** Create Cantrip app and test targets, a dedicated bundle identifier, signing configuration, icons, privacy disclosures and an isolated data directory. Leave existing Hex installs and their credentials untouched. Start from the [simulator build guide](../ios/docs/build-and-test.md) with Xcode 26+ and XcodeGen 2.46+. Those instructions currently build Hex.
2. **Make recording dependable.** In the app, show the selected microphone, available storage, elapsed time, input levels and an accessible Stop control. Start the timer when samples arrive. Request microphone permission before opening the session. Support the [background audio mode](https://developer.apple.com/documentation/avfaudio/avaudiosession/category-swift.struct/record) for an active, user-started recording. Test screen lock, calls, Bluetooth disconnects and route changes. On interruption, preserve the last durable samples, mark the gap and offer to continue.
3. **Store the take first.** Write audio incrementally under a stable take ID in protected app storage. Use atomic checkpoints. Recover a readable prefix after termination and explain where capture ended. Save raw, processed and delivered text separately. Keep versions until explicitly removed, show disk use and allow export of a complete take. Provide a retention choice and explain how backups affect privacy. Treat canceled takes consistently with desktop.
4. **Process when ready.** Start with a supported local speech engine. Add independently chosen cloud recognition and editing, with provider keys in the app’s Keychain and explicit disclosure of what each provider receives. Use the [desktop recovery behavior](../README.md#long-dictation-and-recovery) for ordered chunks, adaptive budgets, fallback and saved progress. A suspended app can resume from a checkpoint on return. Never require a network request to open a saved draft.
5. **Deliver deliberately.** Offer selectable text, Copy and the system share sheet. Include a reading view with the original beside revisions, a visible recovery action and a way to retry editing without resending audio. Adapt the dithered horizon and activity meter to Dynamic Type, VoiceOver and Reduce Motion.

## Optional keyboard and controls

Once the app works alone, add a keyboard and a Live Activity under separate Cantrip identifiers. A user can start a session in Cantrip, return to the editor and explicitly insert a completed result. Share only short-lived commands, state and the chosen result through a dedicated App Group. Keep credentials and the audio archive private to the app. Bind the handoff to one take and clear it after acknowledgement. Reject stale results and duplicate insertion after extension restart. Leave a copy in the app if the keyboard is unavailable, the field changed, Full Access is denied or the destination excludes custom keyboards.

## Evidence required before calling it supported

- Run unit and simulator tests against the Cantrip targets. Replay the desktop fixtures for reordered sections, missed words, errors on the final chunk, key rejection, offline recovery and a restart mid-write. Verify no raw text, credentials or audio leak into logs.
- On physical iPhones at the supported OS floor and a current OS, complete 5-, 15-, 45- and 90-minute takes. Verify that the exported audio duration and transcript end match the fixture. Force a call, screen lock, network loss, low storage, termination and keyboard eviction. Distinguish a recoverable partial take from a complete one.
- Validate novice setup, permission denial, upgrade, deletion, accessibility and explicit insertion in several apps. Review microphone and background behavior, entitlements, privacy labels and third-party notices. Only advertise a beta after a Cantrip-signed TestFlight build passes the [device checks](../ios/docs/verification.md).

See the [platform intent](../intent/platforms.md) for the user-visible acceptance criteria.
