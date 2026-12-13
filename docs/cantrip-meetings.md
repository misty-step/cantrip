# Record a meeting on Mac

Open **Meetings**. Allow microphone and **System audio** access so Cantrip can hear you and the other participants. Calendar access is optional. A calendar reminder can help you join a call.

Before enabling Meetings, check **General → More settings → Speech model**. Meetings uses the same speech selection and audio permission as dictation. With cloud transcription enabled, your speech providers can receive audio from both sides of the call. Choose a local speech model or deny cloud audio to keep the recording on this device. Check **Meetings → Settings** separately for summaries. If you choose OpenCode, its configured model receives transcript text.

## Decide when to record

1. Leave **When a call starts** on **Ask each time**, then select **Turn on Meetings**.
2. When Cantrip recognizes a call, choose **Record** or **Not now**. If there’s no prompt, use **Start recording** in Meetings or **Record meeting** in the menu bar. Make sure everyone knows you’re recording.
3. Watch the recording indicator. **Microphone is silent** means Cantrip is receiving silence from your mic. Check the selected input and mute switch. System audio captures other participants separately.
4. Choose **Stop & transcribe** in the menu bar. Open the meeting to read the timestamped transcript and review any notes.

In **Meetings → Settings → Calls**, make exceptions for individual apps and websites. **Always record** starts capture without a prompt. **Don’t offer** leaves manual recording available. Turning Meetings off stops an active recording and keeps what you captured.

## Find the recording again

The meeting list and search are separate from dictation History. If you see **No speech was transcribed**, choose **Reveal files** to open the folder with the saved audio. The recording stays in Meetings, including when a final pass after a restart finds no words. If Cantrip quit during capture, reopen it with Meetings enabled and the speech model ready so it can finish the transcript.

Check meeting and audio retention in **Meetings → Settings**. Automatic expiry leaves exported Markdown alone. **Trash recording & Markdown** moves both to the Trash. The dictation archive has its own retention settings.

Read saved meetings from a terminal without opening the app.

```sh
cantrip meetings list --since 7d --json
cantrip meetings show latest --md
cantrip meetings search --meeting latest 'release schedule'
```

See [the transcript CLI](transcript-cli.md) for time ranges, chapters and subtitles.
