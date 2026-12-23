# Carry a take in your pocket

A speaker should be able to leave a long voice note without a keyboard, account or provider setup. Capture starts in Cantrip after an explicit Record and microphone consent. Show the actual input and elapsed audio. When samples stop or the signal stays silent, name the problem in words and let the user stop. A talking animation can never stand in for evidence of sound.

Each take has its own protected folder in the app. Keep independently playable original audio, the transcript and any later edits. Save completed work even if recognition, a model download, sharing or a future keyboard fails. Label interrupted audio and keep whatever is readable. Never quietly splice across an interruption. Keep a note available offline after relaunch. Offer local playback, another attempt at transcription, Copy and system sharing of the chosen text or sound. Explain what is stored and which data leaves the device.

An active recording must survive locking the phone where the system allows background audio. Periodically synchronize bytes already written and request a checkpoint on backgrounding. Treat a failed write or a file shorter than the confirmed recording as an interruption. If a completed transcript cannot be saved, keep the text available for immediate copying and a save retry, and label it unsaved.

The phone works alone. A keyboard may insert a deliberately shared result once in a supported field. Never hand microphone ownership, the archive or credentials to the extension. Keep the containing app usable when a field excludes keyboards or access is denied. Follow the same explicit audio and transcript choices as the desktop before enabling any cloud route.

## First iPhone beta

A completed take starts on-device transcription automatically, independently of the detail screen. Opening another note, starting a new recording or locking the phone must not discard work. When iOS interrupts processing, resume unfinished work when the app can run again. Never overwrite an earlier revision. Let a person retry a failed job explicitly. After an interrupted capture let them review and choose whether to transcribe. Never treat a partial take as complete.

Search the local library by title and transcript. Give each note a useful title, allow renaming, show storage use and confirm deletion of one note with all its versions. Make it clear the archive is local and excluded from backup. Offer optional Clean and Elevate on compatible devices. Each edit starts from the selected raw transcript. Preserve that source and previous edits if generation fails.

A shortcut should let the user start and stop without finding the app. Make the live session visible, keep private content off the lock screen and route controls to the same recorder. If capture cannot start safely, explain how to record in the app. Copy and sharing remain explicit. No account, keyboard extension, API key or network inference is required.

## Optional connections

Start with Apple Speech for transcription and Apple Intelligence for editing where available. Keep recording, local search and export available even when neither model can run. Let people explicitly choose Gemini or OpenRouter for a transcription or an edit, separately, for one note or for every new recording. Explain whether the recording or only a transcript will be sent. A failure may return to the device. Never silently expand permission, route to another cloud, submit a backlog or send titles for automatic generation. Keep provider credentials on the device and outside every export.

Show the iPhone privacy policy in Connections without requiring an account or a network request. Before each OpenRouter edit, name the selected action and requested model, explain what the router and model host receive, and offer Cancel. A confirmation covers only that note, raw revision and mode. A choice for new recordings is separate. Keep it off until a person confirms it on that phone. Apply it only to recordings finished while it is on, and stop at once when it is turned off. Never treat saving a key as permission to send a transcript.

A person may connect their own storage account through Files independently of model selection. Make the scope and destination explicit before copying any notes. Preserve original sound, transcript revisions, edits and titles. Never publish a partial recording as complete, erase a local note because a remote file is gone, or replace a different version. Distinguish a completed local copy from confirmed remote delivery. Disconnecting must leave local work intact. Keep this export separate from the [encrypted account](account.md).

A desktop user may explicitly publish completed dictation takes into the same folder format. Keep that action separate from connecting the phone. Preview the scope first. Publish only original sound and named text outputs, with the minimum data to restore them. Do not copy provider receipts, window context, account data, unfinished captures, or private logs. Never rewrite a conflicting note or treat a device-side deletion as a request to delete the other copy.

## Recording on an iPhone

Keep audio-session operations and file finalization off the UI thread. After Stop, wait for recording to finish and check the file against the duration before confirming success. Distinguish an interruption, a damaged or short recording, a failed save and a pending check. A warning should identify what failed and keep the playable original. An earlier callback cannot finalize a later take. Expose only non-content diagnostics.

Give immediate feedback on Record. With consent, prepare the protected destination alongside audio activation. Foreground capture must not wait for optional lock screen presentation. A shortcut still needs a visible Live Activity before capture. Distinguish preparation, the first advancing audio clock, silence and saving. Measure tap to first audio without recording any personal information.

Animate the idle cover while visible. Keep that motion distinct from live input. Drive the Stipple field with fresh microphone levels. Speech should visibly move the particles and quiet should let them settle. Keep the controls responsive. Honor Reduce Motion and avoid invalidating the whole notebook on every sample. Use a concise plain-text title in the transcript’s language. When a generated title cannot be trusted, use words from the transcript.

## Evidence

Record synthetic speech, silence and a long note. Interrupt capture and processing independently. Reopen, verify the last confirmed playable samples and compare every completed transcript with its previous version. Retry a failed stage, copy the result and export the original. Test keyboard refusal, screen lock, call interruption, device changes and denied permissions on physical iPhones. Distinguish implementation experiments from a signed, supported release.

## Apple release

For the private Apple beta, use Gemini Transcribe 1 for cloud recognition and OpenRouter for text edits, each explicitly chosen for one note or for new recordings. Default both cloud edits to the model chosen on another device, or Gemini Helium. Allow separate model choices for Clean and Elevate, including GPT-6.1 Terra. Keep Inkling out of iPhone cloud requests. An on-device-only processing switch blocks new requests for both audio and text, including queued work. Files and pairing are independent choices. Never offer a credential for an unsupported operation. Keep the local Apple fallback. Pairing grants neither operation. Allow a paired Mac's completed dictations in the library and in search with explicit version copy and audio retrieval. Keep shipping builds traceable by version, build number and revision. TestFlight must contain only the standalone iPhone app and its controls.
