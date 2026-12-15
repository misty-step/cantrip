# Cantrip on macOS and Linux

Start with the [Mac download or Linux preview](cantrip-releases.md). Back up your settings and recordings before switching from v0.1.x. Build instructions follow for developers.

## Mac

The app runs on Apple silicon with macOS 15 or later. To build the app and its capture helper, install stable Rust, Python 3, CMake and Xcode 26 or later with the macOS 26 SDK and Metal toolchain. From the repository root, build and verify the bundle before installing.

```sh
./scripts/install-cantrip.sh --build-only
```

Inspect `target/app/Cantrip.app`. The script uses a local Developer ID identity if available. For an ad-hoc development build on a clean machine, set `CANTRIP_CODESIGN_IDENTITY=-`. Local signing alone does not establish notarization. To install the staged bundle and link the command in `~/.local/bin`, run `python3 scripts/activate-cantrip.py`. Finish active work before upgrading. See the [rollback instructions](../README.md#start).

Open Cantrip from Applications. Grant Microphone access to record and Accessibility access to insert text. If a shortcut stops working after an upgrade, check the permissions for Cantrip in System Settings under Privacy & Security.

## Linux

The Linux preview opened on virtual X11 and Wayland desktops. Check microphone capture, shortcuts and paste on your own desktop. Start with an AVX2 processor, stable Rust and Ubuntu 24.04. These native build dependencies follow the [fork’s Linux build job](../.github/workflows/build-cantrip.yml).

```sh
sudo apt-get update
sudo apt-get install build-essential clang cmake pkg-config python3 libasound2-dev \
  libssl-dev libgtk-3-dev libxkbcommon-x11-dev libx11-xcb-dev libfontconfig1-dev \
  libfreetype-dev libxcursor-dev libxi-dev libxrandr-dev libopenblas-dev \
  libvulkan-dev glslc libshaderc-dev
CC=clang CXX=clang++ BLA_VENDOR=OpenBLAS OPENSSL_NO_VENDOR=1 \
  cargo build --locked --release --bin cantrip
./target/release/cantrip
```

Use ALSA or PipeWire with ALSA compatibility. The window requires a Vulkan driver even with CPU speech recognition. On Wayland, install `wl-clipboard` for `wl-copy`. The desktop needs a GlobalShortcuts portal or a manual binding. Paste depends on `wtype` or the RemoteDesktop portal. On X11, test both shortcuts and paste in a scratch editor. Keep History available for manual copy if insertion fails. The [inherited platform reference](linux.md) covers desktop-specific limitations. Its installer commands target upstream Hex.

## First take

1. In General, click the shortcut to change it. Under **Cloud access**, **Transcription** allows a provider to receive audio from dictation and meetings. **Editing** allows a provider to receive dictation transcripts. New profiles start with both switches off. Existing profiles keep their selections. Under **More settings**, choose the microphone and models. Prepare a local model or [configure provider keys](../README.md#start).
2. Under **Dictation**, choose **Raw** to skip generative editing. **Clean** and **Elevate** can send transcript text for editing, including when recognition runs locally.
3. Dictate into a scratch note. Check the inserted text and its History entry. Try a short take before relying on the setup for a long brief.
4. Open General → More settings → Local archive and check available disk space. The default archive keeps new intentional recordings and their text independently of History. Budget roughly 115 MB per hour. Include it in your backups.

For an interrupted session or failed cleanup, follow [long dictation and recovery](../README.md#long-dictation-and-recovery). It covers text-only retries, audio recovery, retention settings and deleting stored copies.

## Recording shortcuts

Open **General → More settings → Recording shortcuts**. Click **Set shortcut** beside any output and press a distinct key combination. New slots start unassigned. Your existing raw binding and usual dictation shortcut still work. Paste last keeps the previous text.

On macOS, press an output shortcut with a letter or other key once to start hands-free. Press the same shortcut again to finish. During any hands-free keyboard take, a different output shortcut changes what the entire recording will produce. The clock keeps running. Escape stays with your editor. Modifier-only shortcuts keep their usual activation behavior.

If your main shortcut is **Option** with either side enabled, try this with Hold or double-tap selected.

1. Double-tap right or left Option to start.
2. Tap both Option keys together to cycle through the assigned outputs below. You can also use an output shortcut directly.
3. Tap Option once to finish. Check the result in the original app.

When an Audio file key is assigned, recordings that can switch to audio defer recognition until you finish. This keeps the whole take out of transcription if you choose Audio. Live text and spoken stop phrases need streaming and are unavailable on those takes. Ordinary holds keep their normal behavior.

| Output | Settings key | Result |
| --- | --- | --- |
| Audio file | `audio_dictation_hotkey` | Attach a 16 kHz mono WAV directly, with no speech or editing request. |
| Raw transcript | `raw_dictation_hotkey` | Paste the recognizer’s words without processing. |
| Clean | `clean_dictation_hotkey` | Use Clean for this take. |
| Elevate | `elevate_dictation_hotkey` | Use Elevate for this take. |

Choose a receiving app that accepts pasted files. Cantrip never presses Return for a file. If the destination changes or automatic paste is unavailable, look for the copied-file notice and paste manually. A successful paste keystroke cannot tell Cantrip whether an app accepted the attachment. Check the composer before sending. A receiving app or clipboard manager can keep or upload a copy.

For an earlier recording, open History and choose **Copy audio**. An audio-only entry can be transcribed later. The receiver gets a separate file so changes to it leave your original intact. Even with the archive off, file transfer needs a temporary WAV. Cantrip removes copies in its private `attachments` directory after 24 hours on a subsequent background sweep while running. Deleting an archive or History entry does not revoke copies already shared.

## Vocabulary and recent activity

Open **Vocabulary** in General to add names, technical terms and alternate pronunciations. New profiles start empty. Terms and replacements explicitly saved in the configuration remain in effect. The same list is available to [agents](cantrip-agents.md).

**Recent activity** counts recorded time in retained History. Today is on the right. With 24-hour retention it covers only that window. The chart disappears when there is no activity or History is off. It never scans the archive.

## Choose a model

In **General → More settings**, open **Speech model** or, with Clean or Elevate selected, **Cleanup model**. Cantrip checks Gemini and OpenRouter independently using your configured keys. Opening the list sends no recording, transcript or search query. Search by model name or ID, or select a provider to narrow the list. Look at the provider alongside the name, since the same model can be available directly and through OpenRouter. Choose a row to apply it or press Escape to keep your settings. Clean and Elevate remember separate choices.

If the list is incomplete, check the status beside each provider and use Refresh. **No key** means that Cantrip could not find a credential. **Key rejected** means the provider refused access. A listed model may still have quota, account or privacy restrictions. Open **Local models** in Speech for on-device options even when both providers are unreachable.

## Customize Clean and Elevate

This editor is available when you build from source. The v3.8.2 downloads predate it.

Open **General → More settings → Prompts and reasoning** under the editing styles. Switch tabs to edit either prompt without changing the style of your next dictation. Press Return for a new paragraph. **Save** or ⌘Return (Ctrl+Enter on Linux) applies both drafts. **Cancel** discards them. **Use default** restores the current tab’s built-in instructions and leaves reasoning alone. Save to keep the change.

The prompt replaces the instructions sent to generative editors, including local ones. Cantrip appends vocabulary hints and sends the transcript separately. Keep any instructions you care about, such as returning only the edited text. Raw and the fixed Cleanup v3 model skip these prompts.

Choose a reasoning level for the selected cloud model and, when available, its backup. Each style remembers the choice for each model. **Model default** leaves the decision to the provider. Higher levels can take longer and cost more. With cloud editing off, you can still edit the prompts.

For configuration files, set `prompt` in `[post_processing.clean]` or `[post_processing.elevate]`. An absent prompt inherits the original shared `prompt_override`. An empty string explicitly restores the built-in instructions. A style’s `reasoning` table maps full model IDs to levels and takes precedence over the older route settings.

```toml
[post_processing.clean]
prompt = "Keep my phrasing. Fix punctuation. Return only the edited text."

[post_processing.clean.reasoning]
"openai/gpt-6.1-terra" = "low"
```

The selector uses [OpenRouter reasoning levels](https://openrouter.ai/docs/guides/best-practices/reasoning-tokens) for OpenRouter routes. Individual models can ignore the request. For [direct Gemini thinking controls](https://ai.google.dev/gemini-api/docs/thinking), Cantrip offers the levels it recognizes for that model. On Gemini 2.5, Low, Medium and High request budgets of 1,024, 4,096 and 8,192 tokens respectively.

## Follow a dictation

While the microphone is open, [three waves of light](../design/cantrip-gallery/cantrip-hud.mp4) follow the input level. In the current source build, each wave is made of small dots. The trails swell as you speak and settle during pauses. On Mac, the mode and timer appear for about a second and a half when you start hands-free from the keyboard or change output. Hover over the waves to see them again. For a held shortcut, hovering shows just the time. Clicks and typing still go to the app underneath. On a Mac with the notch indicator enabled, look just below the camera.

A crossed-out microphone and **No audio** appear after two seconds without an initial signal or if audio callbacks stop. After sound has been detected, a quiet pause gets six seconds. Recording continues. Check your mute switch, microphone choice and input level. The warning clears as soon as the signal returns. Background noise can count as sound.

When you stop recording, fine trails flow inward during transcription and curl around each other during cleanup. An amber ripple means Cantrip is saving a WAV. A check mark between two amber trails confirms delivery in the source build. In v3.8.2 a spark marks success. A red cross means something went wrong.

After two seconds, **Transcribing**, **Editing** or **Saving** identifies the current step. In the source build, a long take shows the part count beside the stage as soon as a batch starts. **Editing · 4–6/8** means Cantrip is editing parts four through six of eight. After five seconds, a clock shows how long you’ve been waiting. With Reduce Motion on, each shape holds still. Brightness follows your voice, and each step and the final confirmation appear immediately.

## Offline backup

General shows whether the listener is ready to record. Check the separate **Offline backup** status at the bottom before going offline. Preparation runs in the background at launch and when settings change. If setup is incomplete, check connectivity and free space. Cantrip retries automatically. Preparation can download models without changing the primary providers or sending recordings.

- **Speech.** Gemini can try OpenRouter Audio when `fallback_openrouter` is enabled. Either cloud provider can then use a compatible local model. Cantrip reuses installed weights or downloads and verifies Parakeet v3 (about 740 MB) or Whisper Large v3 Turbo, depending on language. Earlier `fallback_local = false` entries remain readable for recovery of old takes. They no longer disable local recovery.
- **Cleanup.** If the cloud editors fail, Cantrip tries Apple Intelligence where available, then an installed copy of Ollama. Cantrip starts and stops its own local Ollama process with cloud features disabled. You can leave your own service stopped or running. If Ollama has no suitable model, online preparation can pull `qwen3:1.7b`. Allow extra disk space for these weights. Cantrip does not install the Ollama application.
- **Limited editing.** For an English language selection, Cantrip also prepares Cleanup v3, a small editor for structural cleanup. Full offline Elevate and other languages require a compatible generative editor. If all editors fail, Cantrip keeps basic cleanup. Raw and disabled editing skip editor preparation.

To prepare ahead of time from the terminal, run the first command while online. The second command tests a file with Cantrip's speech and editing cloud requests and automatic backup downloads disabled. The flag applies only to that command. It has no effect on independent scripts or other integrations.

```sh
cantrip cloud prepare-offline --language en
CANTRIP_OFFLINE=1 cantrip cloud transcribe sample.wav --provider gemini --language en --postproc
```

Preparation checks availability. Recognition and editing can still make mistakes. A first download cannot finish without a connection. If speech recognition cannot finish, keep the archived recording and try **Transcribe again** once setup is complete.

## When cleanup falls back

Open General to change either model or switch between Raw, Clean and Elevate. Choose Vocabulary under Dictation. Language and shortcut behavior live in More settings. Missing required keys and an unassigned shortcut appear at the top. A configured key may still be rejected by the provider. Correct its source before retrying. A service rate limit calls for a later retry.

Clean and Elevate use the first complete, nonempty edit. If a provider fails, sends an empty or malformed response, or reports that it stopped early, Cantrip gives the next available editor the original section and the same instructions. If every editor fails, that section gets basic cleanup.

In the source build, a complete edit from a backup model finishes quietly. History shows the model used and the reason for switching. A partial edit or a fallback to basic cleanup still gets a warning.

An OpenRouter 402 can mean the key cannot cover the maximum cost of a request, even if the account has credit. Cantrip requests room for each section and its reasoning level separately. For a **key spending limit**, check the key’s remaining allowance. For a **concurrent request budget**, wait for other requests to finish. [OpenRouter limits](https://openrouter.ai/docs/api-reference/limits) explains both.

Models can change meaning. Compare important details with the original transcript in History. Choose **Retry cleanup** to edit the saved text again without sending audio.

The [previous v3.8.1 download](https://github.com/misty-step/cantrip/releases/tag/v3.8.1) also checked wording and numbers. You may see **Kept your original numbers** or **Kept your original wording** on those takes. Version 3.8.2 leaves those judgments to the editor. Older `*.rejected-*.json` files contain private drafts. Cantrip never reuses them as successful edits or sends them to another model.
