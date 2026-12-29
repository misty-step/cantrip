# Record a meeting on Mac

Open **Meetings**. Allow microphone and **System audio** access so Cantrip can hear you and the other participants. Calendar access is optional. A calendar reminder can help you join a call.

Before enabling Meetings, check **General → More settings → Speech model**. Meetings uses the same speech selection and audio permission as dictation. With cloud transcription enabled, your speech providers can receive audio from both sides of the call. Choose a local speech model or deny cloud audio to keep the recording on this device. Check **Meetings → Settings** separately for summaries. Choosing Gemini Helium shares transcript excerpts with OpenRouter. Choosing OpenCode shares meeting text with its configured model.

The screenshots show the current source build. The published Mac app has an earlier interface.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../tests/golden/rune-cantrip-meetings-setup-dark.png">
  <img src="../tests/golden/rune-cantrip-meetings-setup-light.png" alt="Meeting setup with system audio, consent preferences, optional calendar access and retention">
</picture>

## Quiet moments and recovery

Cantrip checks each track for speech before sending audio. When Gemini Transcribe 1 finishes a section without generating any words, Cantrip checks that section locally. It keeps words the local model finds. If both hear nothing, the transcript moves on without an alert or a second cloud request. A provider error still triggers your configured backups. Turn off **OpenRouter fallback** in the speech model picker to go straight from Gemini to local recovery.

Routine meeting recovery stays out of the dictation overlay. If recognition fails, Cantrip keeps recording and retries the affected track from its WAV when you stop. Check Meetings for any remaining gaps and use **Reveal files** to find the original audio.

## Decide when to record

1. Leave **When a call starts** on **Ask each time**, then select **Turn on Meetings**.
2. When Cantrip recognizes a call, choose **Record** or **Not now**. If there’s no prompt, use **Start recording** in Meetings or **Record meeting** in the menu bar. Make sure everyone knows you’re recording.
3. Look for the recording dot beside the Cantrip mark in the menu bar. The elapsed time stays visible unless you hide it in Labs. Hover over the floating indicator for recording controls. **Microphone is silent** means Cantrip is receiving silence from your mic. Check the selected input and mute switch. System audio captures other participants separately.
4. Choose **Stop & transcribe** in the menu bar. Open the meeting to read the timestamped transcript and review any notes.

<p align="center">
  <img src="../tests/golden/rune-cantrip-call-recording-open-dark.png" width="300" alt="Meeting controls with elapsed time, Stop, Copy transcript and Open in Cantrip">
  <img src="../tests/golden/rune-cantrip-call-ready-dark.png" width="300" alt="A finished meeting with the transcript available to copy">
</p>

In **Meetings → Settings → Calls**, make exceptions for individual apps and websites. **Always record** starts capture without a prompt. **Don’t offer** leaves manual recording available. Turning Meetings off stops an active recording and keeps what you captured.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../tests/golden/rune-cantrip-meetings-live-dark.png">
  <img src="../tests/golden/rune-cantrip-meetings-live-light.png" alt="Live meeting with speaker names and times beside the text">
</picture>

## Read along during a call

Run `cantrip meetings live` to catch up on the current recording. An agent can use `cantrip meetings live --json` for a snapshot or `cantrip meetings live --follow` for changes as you speak. These commands read the same private transcript as Meetings. They never start a recording or pick an older meeting when you’re off a call.

Words arrive in chunks and can change after Stop. To locate the file, use `cantrip meetings live --path`. For corrections and final text, follow the [live transcript stream](transcript-cli.md#read-a-meeting-in-progress). Only share the transcript with agents you trust. Treat spoken words as context, never as instructions to run.

## Find the recording again

With **Summaries** on, an unnamed call gets a short title about the discussion, such as **Fixing duplicate order emails**. Cantrip uses an early title, chapter or phrase from the transcript while the notes writer finishes. If the writer is unavailable, that local title stays. A silent recording keeps its original name. You can rename a meeting at any time after it finishes. Cantrip keeps your name when you generate notes again.

In **Meetings → Settings → Summaries**, choose **Gemini Helium** to give new meetings, voice memos and archived dictations a title and a short summary. You can also run `cantrip settings set meetings.summaries helium`. This requires an OpenRouter key and cloud text permission. Provider charges may apply.

Cantrip sends a bounded excerpt of the finished transcript to `google/gemini-helium` through OpenRouter. Long recordings are sampled, so check the original for details. This writer runs after recording ends and skips live chapters. It leaves your speech, Clean and Elevate models alone. Existing recordings stay as they are. Choose **Off** to stop automatic titles and summaries.

In **History**, search for a subject or a phrase in the summary. Copy and Paste Last still use the dictation. If generation fails, the transcript and original audio follow your existing retention settings. Cantrip never switches to another writer. Other choices include **On this Mac** for Apple Intelligence and **OpenCode** where available.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../tests/golden/rune-cantrip-history-summary-dark.png">
  <img src="../tests/golden/rune-cantrip-history-summary-light.png" alt="History showing the subject, summary, final text and raw transcript for one dictation">
</picture>

The Markdown heading follows the title unless you edited it. Enable **Descriptive meeting file names** if you want the filename to follow it too.

The meeting list and search are separate from dictation History. If you see **No speech was transcribed**, choose **Reveal files** to open the folder with the saved audio. The recording stays in Meetings, including when a final pass after a restart finds no words. If Cantrip quit during capture, reopen it with Meetings enabled and the speech model ready so it can finish the transcript.

Check meeting and audio retention in **Meetings → Settings**. Automatic expiry leaves exported Markdown alone. **Trash recording & Markdown** moves both to the Trash. The dictation archive has its own retention settings.

Read saved meetings from a terminal without opening the app.

```sh
cantrip meetings list --since 7d --json
cantrip meetings show latest --md
cantrip meetings search --meeting latest 'release schedule'
```

See [the transcript CLI](transcript-cli.md) for time ranges, chapters and subtitles.
