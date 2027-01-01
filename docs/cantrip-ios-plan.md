# Cantrip for iPhone

Record a thought, find it later and share the recording or the words. The iOS 26+ [standalone app](../ios/Cantrip/project.yml) works without a Cantrip account, a Mac, an API key or a third-party keyboard.

**Source preview.** There is no Cantrip TestFlight or App Store download yet. The first device test exposed issues with Stop, the meter and note titles. The fixes still need a physical retest. Use disposable notes until the [device checks](#verify-on-an-iphone) pass.

<p align="center">
  <img src="../ios/Cantrip/Tests/Library.png" width="680" alt="Capture and library components rendered in light and dark with a synthetic take that needs review and a silent recording">
</p>

## Record a note

1. Open Cantrip and tap **Record**. Allow microphone access. The idle current drifts before capture. Wait for **Recording**, then check that the timer advances and the particles respond to your voice. **No sound detected** means the signal has been very quiet or stopped advancing for two seconds. Recording continues through pauses.
2. Tap **Stop**. Cantrip checks the recording and starts transcription on this iPhone. You can open another note while it works. Apple Speech uses the phone’s language and may need to download speech assets first. On supported languages Cantrip can also use Apple’s local dictation model.
3. Open the note to play it, share a WAV or copy text. **Clean** removes filler and repetition. **Elevate** reorganizes your words. Choose an edit and tap its action to run it locally with Apple Intelligence on a compatible, enabled device. Every edit starts from the selected **Raw** transcript. An unavailable editor leaves the other versions readable.
4. Search by title or words in any saved transcript or edit. Cantrip requests a short, plain title in the transcript’s language. If the model is unavailable or the proposed title looks wrong, the first few words identify the note. This check also applies to older automatic titles. Open **Note options** to rename, transcribe again or delete a note. A name you choose wins over later automatic titles.

### Record with the Action button

1. Tap **Record** in Cantrip, allow the microphone and stop the first note. Open **Connections → Action button** to check microphone access and Live Activities.
2. On a supported iPhone, open [Settings → Action Button](https://support.apple.com/guide/shortcuts/run-shortcuts-with-the-action-button-apdfea15680b/ios). Swipe to **Shortcut**, tap **Choose a Shortcut** and select **Cantrip → Toggle recording**.
3. Press and hold to start. Hold again to save and queue transcription. Wait for the [Live Activity](https://developer.apple.com/documentation/appintents/audiorecordingintent) timer to start before speaking.

[Watch the setup walkthrough in the simulator](images/iphone-action-button.mp4)

You can also add **Record with Cantrip** to Control Center or use **Stop** on the Lock Screen. The shortcut requires Live Activities. The Record button in Cantrip works without them.

Open the note and tap **Copy**, then paste into the destination. Only an explicit copy puts text on the clipboard. **Share WAV** and **Share** let you choose a destination for the audio or the selected text.

<p align="center">
  <img src="../ios/Cantrip/Tests/RecordingBanner.png" width="340" alt="Native preview of starting, recording, no sound and stale Lock Screen states">
</p>

## Optional connections

Open Cantrip on your iPhone, return to the notes list and finish recording or searching. Tap the **person icon at the top left** to open **Connections**. **Cantrip account** is the first row. You can still use Apple Speech and Apple Intelligence without pairing.

If you see sliders or a list starting with Apple Speech, check the build at the bottom of Connections. Older kits used the same app name, bundle identifier and version as the first account preview. Open the current project and run the Cantrip scheme with the same signing team and bundle identifier. Keep the installed app and its notes.

<p align="center">
  <img src="images/iphone-record.png" width="240" alt="The Record button and storage location on first launch">
  <img src="images/iphone-connections.png" width="240" alt="Connections shows the account, vocabulary and Action button settings">
  <img src="images/iphone-action-button.png" width="240" alt="Action button setup with microphone and Live Activities status">
</p>

### Use a cloud model for one version

In **Connections**, turn on **On-device processing only** to block new cloud inference, including with shared keys. This leaves Files exports and account sync independent. For optional cloud processing, leave that switch off and save a personal Gemini or OpenRouter API key in **Connections**. The key stays in this phone’s Keychain and can be read while the phone is locked, but not between a restart and the first unlock. Saving it makes no network request. Requests use your provider account and may cost money. Remove a saved key from the same screen.

- For a new transcript, open **Note options → Transcribe with Gemini** and confirm **Send audio**. Cantrip sends up to three minutes per request to Gemini Transcribe 1. OpenRouter never receives a recording from this app.
- For an edit, select the desired raw version and choose **Clean** or **Elevate**. Under **Connections → Cloud edits via OpenRouter**, Clean and Elevate start on **Automatic**, which uses the model from your other devices, or Gemini Helium. Choose Gemini Helium or GPT-6.1 Terra to set either one on this phone. Both use your OpenRouter key. On the note, **Send transcript to OpenRouter** shows the selected model. **Send text once** shares only the selected raw transcript, your vocabulary and editing instructions. Requests ask OpenRouter to deny data collection.
- If the request fails, Cantrip tries the entire input locally. An unsuccessful edit leaves the original and all prior versions available. Cancellation or relaunch never replays a request you confirmed for one note. Note titles are generated locally.

The cloud editor receives the same saved terms as cloud transcription. Apple Intelligence uses up to 80 terms in its instructions. Cantrip applies all saved mishearings on the phone, including those beyond the prompt limit.

### Use your models for every new recording

In **Connections → New recordings**, turn on **Transcribe with Gemini**, **Clean with OpenRouter** or both. Each needs a key saved on this iPhone or shared by another device. Cantrip explains what is sent and asks once. After that:

- Each recording you finish on this iPhone goes to the provider without another question. Notes you already have are never sent.
- If a provider fails, Cantrip tries on the phone and says so on the note.
- This also works for a recording you stop while the phone is locked. If iOS cuts off a long recording, Cantrip goes on from the last part Gemini returned when it wakes or when you open it.
- If iOS cuts off an edit, it starts again in the same way.
- A note with an automatic edit opens on **Clean**. **Raw** is still there.

Both start off, and another device or a restored backup can’t turn them on. Turning one off, or turning on **On-device processing only**, also applies to recordings that are still waiting.

### A note leaves by itself

With **Connections → Cantrip account → Send new notes only**, or **Include existing notes**, a finished note goes to your account without opening Cantrip:

1. When you stop, iOS gives Cantrip about half a minute. It transcribes the note and sends it. A short note is usually gone within that time.
2. If something is still missing, such as a connection, Cantrip leaves one tiny request with iOS. iOS holds it until there is a connection, then wakes Cantrip for the rest. Two scheduled tasks are a second way in. iOS chooses the moment. Starting another recording or opening Cantrip also sends whatever is waiting.
3. If the words aren’t ready after 10 minutes, as with a very long recording, the sound goes first with the name “Audio recording”. The words follow into the same note, and Cantrip keeps asking iOS for time until they are there. A recording in which nobody spoke stays on the phone. If its sound had already gone, Cantrip removes it from the account.

A note has one name in the account, so sending it again replaces it. Cantrip counts a part as sent only after the service confirms it. When nothing is waiting, Cantrip asks iOS for nothing and never wakes. While something is, it tries again after 1, 5, 15 and 60 minutes, then every four hours.

It can’t leave by itself in these cases:

- **The first time.** Open Cantrip once after updating, with the phone unlocked. This lets it read its keys from a locked phone. If you have never recorded on this phone, tap **Record** once and allow the microphone. iOS can’t ask from the Lock Screen.
- After you swipe Cantrip away in the app switcher, or with **Background App Refresh** or the battery’s Low Power Mode in the way, iOS doesn’t wake it. The half minute after a recording still counts.
- After a restart, until you unlock the phone once.
- A recording that a call or another app interrupted. Open it, check where it ends and transcribe it yourself.

### Connect your devices

Open **Connections → Cantrip account** to join the [private account beta](cantrip-account.md). Scan a code from another connected device or paste it privately. Compare both fingerprints before approving. Any connected device can share a provider key, send completed notes or remove another device.

<p align="center">
  <img src="images/iphone-library.png" width="260" alt="The iPhone notes list includes a dictation from another device">
  <img src="images/iphone-shared-note.png" width="260" alt="Copying a Mac dictation without downloading the recording">
</p>

### Keep copies in your own storage account

Choose **Connections → Choose a folder** and select a private folder in iCloud Drive or a compatible provider in [Files](https://developer.apple.com/documentation/uikit/providing-access-to-directories). Confirm before any copy. Anyone who can read that folder can play the recordings and read the text. Cantrip adds no encryption to those files. Use only a location you trust.

While open, Cantrip copies existing and new completed notes into a `Cantrip` subfolder. Each note has a WAV, a recording manifest with its checksum, and individual text versions. Open those files on another device through the same storage provider. **Copy now** retries a transfer. Check the provider for upload status. **Restore missing notes** imports complete folders after checking their audio. It skips notes already on the phone. **Disconnect folder** stops future copies and leaves both sets of files in place.

This Files export uses your storage account. It is separate from Cantrip account sync and does not merge into desktop History. Local deletion leaves copies in Files. Interrupted recordings need manual export.

### Bring desktop takes to iPhone

The [desktop copy tool](../scripts/cantrip-files.py) works on an existing desktop take folder or the entire desktop archive. Point it at a **private** folder your provider makes available on both devices. Choose the parent of the `Cantrip` subfolder. The first command only counts eligible recordings. The second copies the selected recordings and text in readable form. Use Python 3.10 or later.

```sh
python3 scripts/cantrip-files.py "/path/to/one-take" "/path/to/private-folder"
python3 scripts/cantrip-files.py "/path/to/one-take" "/path/to/private-folder" --copy
```

On iPhone, connecting the folder also authorizes **outgoing copies of all completed phone notes**. After the storage provider finishes, tap **Restore missing notes**. The phone reads complete 16 kHz mono WAVs, raw transcripts and known Clean or Elevate versions. Other desktop outputs remain available as text in Files. The tool skips incomplete captures, meetings, retries, logs and provider receipts. Rerun to add new takes. Conflicting files are left alone. For the reverse direction, open the phone’s WAVs and text from the same folder on your desktop.

## Storage and recovery

- Cantrip saves each recording in its own protected folder on the phone, excluded from automatic backups. Copies in Files are off by default. Export anything you want to keep elsewhere before deleting the app or its data. Deleting a note after confirmation removes its audio and all text versions.
- Voice notes shows the total file size. Note options shows individual usage. Mono WAV uses about 86 MB for 45 minutes. Repairing an interrupted recording can require space for a second copy.
- After Stop, Cantrip waits for the recorder to confirm the write, checks the file length and reads its last frame. The two clocks can differ slightly. Only a confirmed recording gets a tolerance of one I/O buffer, capped at 50 ms and 1% of the take. Imports still use the original frame check. During capture Cantrip requests a disk sync about every five seconds and when entering the background. The recorder can still buffer data. These checkpoints cannot guarantee how many seconds survive a crash.
- For any note marked **Check audio**, open it for the reason and listen to the end. A missing completion marker alone cannot prove an interruption. Older notes with no record of the cause stay unverified. Cantrip tries to rebuild a playable copy from complete samples without changing the original. Choose **Transcribe** yourself. Start another recording to continue.
- A completed recording queues automatically. After termination Cantrip resumes outstanding work from the WAV when iOS wakes it or you open it. A failed attempt stays visible for manual retry. Successful retries append a version. If the phone runs out of space saving text, copy the unsaved result before closing Cantrip or free space and tap **Retry save**. Unsaved text held in memory can disappear if iOS terminates Cantrip.

## Build and sign

If you have the generated Xcode kit, skip to [Install on a personal iPhone](#install-on-a-personal-iphone). To build from source, install Xcode 26 or later with the iOS SDK and XcodeGen. From the repository root, run these commands.

```sh
cd ios/Cantrip
xcodegen generate
xcodebuild -project Cantrip.xcodeproj -scheme Cantrip -destination 'generic/platform=iOS Simulator' build
```

### Install on a personal iPhone

1. Install the full [Xcode](https://developer.apple.com/xcode/) with iOS support. Add your Apple Account under **Xcode → Settings → Accounts**. A [Personal Team](https://developer.apple.com/help/account/basics/about-your-developer-account) works for testing. Its provisioning expires after seven days. Run the same project again to refresh it.
2. Open `ios/Cantrip/Cantrip.xcodeproj`. Select the same team for **Cantrip** and **CantripWidgets** in **Signing & Capabilities** with automatic signing enabled. If your team cannot register Misty Step’s identifier, change the project-level **CANTRIP_BUNDLE_ID** to a unique personal identifier. Both targets inherit it. Keep it stable to keep using the same local archive.
3. Connect your unlocked iPhone by cable, trust the Mac, select it as the Run destination and enable [Developer Mode](https://developer.apple.com/documentation/xcode/enabling-developer-mode-on-a-device) when prompted. Choose the **Cantrip** scheme and press **Run**. Grant microphone permission in Cantrip.
4. After setup you can also use [the install helper](../scripts/install-iphone.sh) from the repository root. Run `scripts/install-iphone.sh --check` to check the SDK, pairing and team. `scripts/install-iphone.sh --install` allows Xcode to provision and install a signed Debug build on the single wired iPhone. It does not launch the app. To override the project, set `CANTRIP_TEAM` and `CANTRIP_BUNDLE_ID` in your shell.

### Distribution

| Product | Bundle identifier |
| --- | --- |
| Cantrip | `io.mistystep.cantrip.mobile` |
| Lock Screen and Control Center | `io.mistystep.cantrip.mobile.widgets` |

Use the [internal TestFlight procedure](cantrip-testflight.md) for distribution signing, archive checks and the device release gate.

### Optional keyboard experiment

Run `xcodegen generate --spec keyboard.yml` in the same directory. The separate CantripKeyboardDemo project shares the app ID and will replace the standalone app. Only use it with test notes. Provision `io.mistystep.cantrip.mobile.keyboard` and the app for the dedicated `group.io.mistystep.cantrip.mobile` App Group.

The demo requires Full Access for its shared handoff. Choose **Send to keyboard**, switch back to a supported field and tap **Insert** within two minutes. The keyboard consumes the selected text once, before asking the editor to insert it. It receives no recording, archive or provider credentials. If the field rejects extensions, use Copy. Keep this demo out of distribution until it works without requiring Full Access as specified by [Apple’s keyboard requirements](https://developer.apple.com/app-store/review/guidelines/#extensions).

## Verify on an iPhone

For an upgrade, save a separate copy of any important WAV first. Run over the existing installation with the same team and bundle identifier. Deleting the app removes the local archive.

### First recording after an upgrade

1. Record directly on the phone. Use a disposable 33-second English note. Say “first marker”, speak softly, then loudly, pause in a quiet room for at least three seconds and resume. End with “last marker” and tap **Stop** once.
2. The particles should expand on louder syllables, settle in quiet and restart with your voice. **No sound detected** appears after two seconds below the signal threshold. The timer and Stop button must keep working. Repeat with Reduce Motion enabled and look for brightness changes.
3. Check that the new note opens without a warning. Play the beginning and end, compare the length, check the raw words and confirm a plain English title. Reopen the app and check again. A prior unverified recording should remain playable with its warning. Check that a manual title survives.
4. Record a request such as “Can you send me the research reports by Friday?” Run **Clean** and **Elevate** separately on that **Raw** revision. Both edits should still ask for the reports and keep the deadline. Check for a reply, invented findings or an offer to help. Repeat with each provider you intend to use, using disposable notes.
5. Repeat with an intentional interruption. A partial recording must stay available with a reason to review it. A later recording must finish independently. Repeat once in a Release build without the debugger before judging frame pacing.

If the warning recurs, record the exact message and the stop action. When storage permits, the note folder contains a local `recording-check.json` for failed checks under `Library/Application Support/Takes` in the app container. Compare the recorder clock in seconds with frames divided by sample rate. The report also gives the buffer duration and failure category. No speech, identifiers or paths belong in this report. Keep the container private. A console warning alone cannot establish that audio was lost.

### Before distribution

| Test | Evidence to check |
| --- | --- |
| Record for 5, 15, 45 and 90 minutes, locking the phone during capture | Compare elapsed time, playback, first and last spoken markers and the last transcript words |
| Switch Bluetooth routes, receive a call, force quit and reopen | A complete file or a clearly interrupted note with a playable prefix. No silent splice |
| Start from the Action button and Control Center, then repeat while locked | The second hold saves one note, even during slow startup. A failed start followed by a queued stop never starts another recording. Time follows incoming frames. Silence is visible. An old Stop action cannot end a later recording |
| Deny microphone access, disable Live Activities or remove language assets | Specific instructions for recovery. The in-app recorder remains available when only Live Activities are off |
| Interrupt recognition and editing, retry offline with downloaded assets | Audio and previous versions survive. Reopening restores pending recognition. No duplicate saved result |
| Simulate storage pressure, upgrade and restore | Check write failures, remaining files, backup exclusion, export and confirmed single-note deletion |
| Save a restricted test key and explicitly transcribe or edit synthetic content | Only the selected input leaves the device. Test a revoked key and an offline retry. Verify prior versions and remove the key |
| Turn on both choices under **New recordings** with keys shared from another device and none saved on this iPhone. Lock the phone while recording, stop from the Lock Screen and open Cantrip a minute later | Without another tap, **Raw** says “Gemini completed this version.” and **Clean** says “OpenRouter completed this version.” |
| With the phone locked and Cantrip closed, press the Action Button, say something, press it again and leave the phone alone. Repeat from Control Center and with a podcast playing | Another device shows the note within a minute, once |
| Do the same in airplane mode. Leave it for 20 minutes, turn it off and don’t open Cantrip. Repeat after restarting the phone and unlocking it once | Another device shows the note once. Note how long iOS took |
| Record 45 minutes and stop from a locked phone | The sound and then the words arrive in one note. Note the time and the battery use of Cantrip in Settings |
| Connect a private test folder, open the files from another device, then restore on a fresh installation | Verify the recording checksum, every version and the title. Disconnect and check that new notes remain local |
| Enable VoiceOver, larger text, reduced motion and Dark Mode | Readable recording controls, elapsed time, errors and accessible actions |

### Camera and start time

Use the physical phone directly. In **Connections → Cantrip account → Scan Mac code**, confirm that the rear view fills the scanner and turns with the phone. Cover and uncover the lens. Try an unrelated code, then a fresh code from the Mac. Check both fingerprints before approval. Deny access, return from Settings, cancel, reopen, background and resume. The camera must stop on exit. A missing preview should offer a retry within six seconds. Never save a screenshot of an active code.

With permission granted, profile a Release build using Instruments and Points of Interest. Filter the Capture category for **Record to first audio**. Compare the same phone, input and OS over ten warm and ten cold starts. Inspect the session, writer, start and first advancing clock markers. Separate failures from timings. Start speaking at **Recording** and verify the first and last words in playback. Repeat with Live Activities off and test shortcut refusal. Verify rapid Stop and restart, including a late lock-screen response. Only the foreground path can start without an activity.

## Developer checks

From the repository root, `scripts/iphone-kit.sh` packages the committed revision with a generated Xcode project. `python3 scripts/test-cantrip-files.py` verifies the desktop export with synthetic audio. On macOS 26+ it also compiles and runs the phone’s Swift restore code against that export.

From `ios/Cantrip`, run `./check.sh` on macOS 26+ to exercise synthetic audio recovery, abrupt process exits, save failures, concurrent publication, queue retries, long edits, search, deletion, provider request boundaries, local fallback, folder recovery and the keyboard handoff. `Tests/check-edits.sh --live` runs 15 synthetic requests through each edit mode and checks a title on a Mac with Apple Intelligence available. Check any reported cases for answers, omissions or legitimate rewordings. Neither check plays sound or opens the microphone.

[Cantrip iPhone CI](../.github/workflows/cantrip-iphone.yml) runs `Tests/build-ios.sh` to compile the unsigned release and keyboard variant. `Tests/verify-ios.sh /tmp/cantrip-proof` creates a disposable simulator for a launch and synthetic note walkthrough. Launch a Debug build in a disposable simulator with `--sample-meter` to cycle through soft, loud and silent synthetic input without opening a microphone. This exercises the display only. The simulator ZIP is only for Simulator. The [library](../ios/Cantrip/Tests/Library.png), [capture panel](../ios/Cantrip/Tests/CapturePanel.png) and [Live Activity](../ios/Cantrip/Tests/RecordingBanner.png) component previews use synthetic values on Mac Catalyst. See the [iPhone intent](../intent/ios.md) for the acceptance criteria.
