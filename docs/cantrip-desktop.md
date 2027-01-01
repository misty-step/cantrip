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

### Launch at login on Linux (source build)

Run `cantrip start`, then `cantrip launch-at-login on`. Check with `cantrip launch-at-login` and remove the hook with `cantrip launch-at-login off`. No root access or Hex installation is needed.

Cantrip asks the desktop’s Background portal first. If it’s missing, as on some Omarchy and Hyprland sessions, Cantrip uses an active systemd user graphical session (`io.mistystep.cantrip-login.service`) or an XDG autostart entry (`io.mistystep.cantrip.desktop`). A desktop refusal is not permission to install another hook. Cantrip leaves a separately enabled `cantrip.service` under your control.

If your session runs neither mechanism, turn the switch off and add `cantrip start` to your session’s startup commands instead. If global shortcuts are unavailable, bind `cantrip dictation toggle` in your desktop settings.

## First take

1. In General, click the shortcut to change it. Under **Cloud access**, **Transcription** allows a provider to receive audio from dictation and meetings. **Editing** allows a provider to receive dictation transcripts. New profiles start with both switches off. Existing profiles keep their selections. Under **More settings**, choose the microphone and models. Prepare a local model or [configure provider keys](#api-keys).
2. Under **Dictation**, choose **Raw** to skip generative editing. **Clean** and **Elevate** can send transcript text for editing, including when recognition runs locally.
3. Dictate into a scratch note. Check the inserted text and its History entry. Try a short take before relying on the setup for a long brief.
4. Open General → More settings → Local archive and check available disk space. The default archive keeps new intentional recordings and their text independently of History. Budget roughly 115 MB per hour. Include it in your backups.

For an interrupted session or failed cleanup, follow [long dictation and recovery](../README.md#long-dictation-and-recovery). It covers text-only retries, audio recovery, retention settings and deleting stored copies.

## API keys

1. In **General**, choose **API keys** beside **Cloud access**. This works even with both switches off.
2. Choose **Google AI Studio keys** for [Gemini](https://aistudio.google.com/apikey) or **OpenRouter keys** for [OpenRouter](https://openrouter.ai/settings/keys). Create a personal API key and copy it. Keep management credentials out of Cantrip.
3. Back in Cantrip, choose **Paste and save** for that provider. If a key already exists, choose **Paste and replace**. The API keys panel reads your clipboard only when you press the button and leaves its contents intact. Clear it afterward if needed.
4. Enable **Transcription** for cloud speech or **Editing** for cloud cleanup. Choose models in **More settings** and try a short dictation. Cloud requests can cost money.

**Key found** means Cantrip located a credential. Saving sends no request and doesn’t verify access, funding or model availability. For **Key spending limit reached**, check the [OpenRouter key’s allowance](https://openrouter.ai/settings/keys) or replace it. Retry a failed edit from History.

On Mac, Settings saves to Keychain under `io.mistystep.cantrip.api-keys`. On Linux, it saves to a private file under `keys/` in Cantrip’s application data directory. The account or filename is `GEMINI_API_KEY` or `OPENROUTER_API_KEY`. Settings takes precedence over older credentials without overwriting them. [Environment variables](../README.md#start) take priority over Settings. If you see **Set by** followed by a variable name, change or remove that variable and restart Cantrip.

## When a name sounds wrong

Compare the original transcript with the edit in History. If the speech recognizer already got a name wrong, retrying only the edit gives the editor the same mistake. Check the recording before acting on a disputed detail. Add the preferred spelling under **Vocabulary**. Reserve “Misheard as” for spellings you always want replaced.

Clean and Elevate check for missing spaces before applying your spellings and again after editing. For example, with “sunveil” saved as a mishearing of “SunVale”, “Try sunveil.We agree.” becomes “Try SunVale. We agree.” This also works during basic cleanup if an editor is unavailable. The check looks for common English sentence openings and saved terms. When a period could be part of a technical name, use backticks to keep the text literal. Raw skips sentence spacing.

Clean and Elevate check each edit against the transcript on your device, including edits made in the cloud. If Cantrip detects a changed name, number or saved term, it keeps your words for that section and offers a retry in History. This catches changes like “Sonnet 5.6” becoming “Sonnet 3.5”. You can still correct yourself out loud, as in “in Parlor, no, Frantic”.

On Mac, Elevate can use an installed Parakeet v3 model while it waits for cloud speech recognition. When both readings agree on the surrounding words but differ on a name, the editor can consider a matching spelling from your vocabulary. It gets the disputed passage and the suggested spelling. The second transcript stays in memory on the Mac. This adds no cloud request and never changes the original transcript. The check is best effort and can miss a name.

## Recording shortcuts

On macOS, double-tap Option to start in your usual mode. To choose a different mode before you speak, tap **both Option keys together** and release. In the menu, press **A** for Audio, **R** for Raw, **C** for Clean or **E** for Elevate. You can also click a row or use the arrow keys and Return. Escape dismisses the menu. The gesture uses the standard **Option** binding with either side enabled and **Hold or double-tap** selected.

- **Start with the mouse** from the Cantrip menu bar icon → **Dictation**.
- **Change output** for the entire hands-free take by tapping both Option keys together to cycle. The original recording keeps running.
- **Finish** by tapping Option once or choosing **Stop Dictation** from either menu. Outside the menu, Escape stays with your editor.

No extra global shortcuts are required. If another app needs a shortcut, clear its binding under **General → More settings → Recording shortcuts**. Optional keyed output shortcuts still start hands-free on one press, switch to a different output or finish on a second press of the selected shortcut. Modifier-only shortcuts retain their activation behavior. Choosing an output for one take leaves your default alone.

When Audio is available during a take, Cantrip waits until you finish before starting recognition. If a spoken stop phrase needs streaming and you haven't assigned an Audio key, Audio is unavailable once text recording starts. Choose Audio at the start to keep that recording out of recognition. Ordinary holds keep their normal behavior.

| Output | Settings key | Result |
| --- | --- | --- |
| Audio file | `audio_dictation_hotkey` | Attach a 16 kHz mono WAV directly, with no speech or editing request. |
| Raw transcript | `raw_dictation_hotkey` | Paste the recognizer’s words without processing. |
| Clean | `clean_dictation_hotkey` | Use Clean for this take. |
| Elevate | `elevate_dictation_hotkey` | Use Elevate for this take. |

Choose a receiving app that accepts pasted files. Cantrip never presses Return for a file. If the destination changes or automatic paste is unavailable, look for the copied-file notice and paste manually. A successful paste keystroke cannot tell Cantrip whether an app accepted the attachment. Check the composer before sending. A receiving app or clipboard manager can keep or upload a copy.

For an earlier recording, open History and choose **Copy audio**. An audio-only entry can be transcribed later. The receiver gets a separate file so changes to it leave your original intact. Even with the archive off, file transfer needs a temporary WAV. Cantrip removes copies in its private `attachments` directory after 24 hours on a subsequent background sweep while running. Deleting an archive or History entry does not revoke copies already shared.

## Vocabulary and recent activity

Open **Vocabulary** in General to see, add, change or remove names, technical terms and what Cantrip hears instead. On Mac, use **Vocabulary → Add Term…** in the menu bar. On Linux and Windows, choose **Add to vocabulary…** in the tray.

The list combines desktop and account words with terms and corrections from `~/.config/cantrip/config.toml`. General counts the words shown. The sheet reports extra file entries, including long snippets and corrections containing commas. They still work locally. When two corrections overlap, Cantrip keeps a saved spelling intact so a second correction cannot change it again.

You can still edit the file by hand. The sheet picks up changes when your edits are saved. Removing a file term in the sheet removes it from the file. New terms go into desktop settings. [Agents](cantrip-agents.md) can work with the same list.

### Personal glossary

The glossary starts empty. In `~/.config/cantrip/config.toml`, edit the existing
`[vocabulary]` section (or add it once). For example:

```toml
[vocabulary]
terms = [
  "Mirrodin", "Omarchy", "Overmind", "Manaburn", "Marmalade", "Cantrip",
  "Scry", "Proviso", "PitchRail", "Better Auth", "TanStack", "Supercortex",
  "Simulacra", "Misty Step", "Phaedrus", "Kaylee", "Hyprland",
]
```

With the app running, `cantrip glossary add "Better Auth"`, `cantrip glossary list`
and `cantrip glossary remove "Better Auth"` use the same authenticated
`/control` vocabulary-add, vocabulary-list and vocabulary-remove operations as
`cantrip vocabulary`. Use `cantrip cloud glossary --json` to inspect hints and
omissions without a running app. File terms come first. Duplicate spellings
ignore case. Gemini Transcribe, text-based speech prompts and generative Clean and Elevate
share the same first 1,000 terms. Additional terms remain saved and are listed
as omitted by `cantrip cloud vocabulary`. These are
contextual hints, not mandatory replacements. Only include terms you are
comfortable sending to the enabled providers.

**Recent activity** counts recorded time in retained History. Today is on the right. With 24-hour retention it covers only that window. The chart disappears when there is no activity or History is off. It never scans the archive.

## Choose a model

In **General → More settings**, open **Speech model** or, with Clean or Elevate selected, **Cleanup model**. Cantrip checks Gemini and OpenRouter independently using your configured keys. Opening the list sends no recording, transcript or search query. Search by model name or ID, or select a provider to narrow the list. Look at the provider alongside the name, since the same model can be available directly and through OpenRouter. Choose a row to apply it or press Escape to keep your settings. Clean and Elevate remember separate choices.

**Automatic** follows the selected provider’s available models. If a saved choice disappears or the provider reports it missing, Cantrip tries a compatible replacement on that provider without changing your preference. General shows **Saved model unavailable**. Select **Use … instead** to keep the replacement. If no compatible model is available, your configured recovery options still apply. Failed edits can fall back to basic cleanup.

Cantrip checks active cloud routes as you open General and dictate. It reads Google’s model list and OpenRouter’s account-filtered list. When Google omits input types, Cantrip can also read OpenRouter’s public model list to match exact Google IDs. That public request includes no credentials or model selections. Unconfirmed audio support never qualifies a model for automatic selection. A catalog connection failure alone does not retire your choice.

If the list is incomplete, check the status beside each provider and use Refresh. **No key** means that Cantrip could not find a credential. **Key rejected** means the provider refused access. A listed model may still have quota, account or privacy restrictions. Open **Local models** in Speech for on-device options even when both providers are unreachable.

## Customize Clean and Elevate

This editor is available when you build from source. The v3.8.2 downloads predate it.

Open **General → More settings → Edit prompts** under the editing styles. Switch tabs to edit either prompt without changing the style of your next dictation. Press Return for a new paragraph. **Save** or ⌘Return (Ctrl+Enter on Linux) applies both drafts. **Cancel** discards them. **Use default** restores the current tab’s built-in instructions and leaves reasoning alone. Save to keep the change.

The prompt replaces the instructions sent to generative editors, including local ones. Cantrip appends vocabulary hints and sends the transcript separately. Keep any instructions you care about, such as returning only the edited text. Raw and the fixed Cleanup v3 model skip these prompts.

Select **Clean** or **Elevate**, then choose **Reasoning effort** beside **Cleanup model**. The choice saves immediately. A configured backup can have a separate level. Each style remembers the choice for each model. **Default** leaves the decision to the provider. Many models then reason at a medium level, which can make a short edit take 20 seconds. A lower level is often enough. Higher levels can take longer and cost more. With cloud editing off, you can still edit the prompts.

For configuration files, set `prompt` in `[post_processing.clean]` or `[post_processing.elevate]`. An absent prompt inherits the original shared `prompt_override`. An empty string explicitly restores the built-in instructions. A style’s `reasoning` table maps full model IDs to levels and takes precedence over the older route settings.

```toml
[post_processing.clean]
prompt = "Keep my phrasing. Fix punctuation. Return only the edited text."

[post_processing.clean.reasoning]
"openai/gpt-6.1-terra" = "low"
```

The selector uses [OpenRouter’s reasoning controls](https://openrouter.ai/docs/guides/best-practices/reasoning-tokens) or [Google’s thinking controls](https://ai.google.dev/gemini-api/docs/thinking). Cantrip narrows the choices to the levels listed for the model. If the catalog doesn’t confirm support, **Unavailable** replaces the menu and Cantrip leaves reasoning up to the provider.

## Follow a dictation

Open **General → More settings → Dictation overlay**. Choose **Stipple** for [three loose trails of light](../design/cantrip-gallery/cantrip-hud.mp4) or **Eddy** for particles that curl back through the stream. The preview uses a sample rhythm, not your microphone. Changing the style leaves the position alone.

Start a take in your destination app. A quiet signal means Cantrip is listening; the pattern grows with your voice. If it stays quiet while you speak, check your mute switch and microphone selection. On release the pattern changes rhythm and shifts toward blue as Cantrip works. A gold finish confirms delivery. With Reduce Motion on, brightness replaces movement.

While you speak, the signal shows your output. **Raw** mixes warm graphite, gold and alabaster. **Clean** uses cobalt, glacier blue and silver. **Elevated** uses terracotta, amber and ivory. **Audio file** uses plum, lilac and pearl. The colors fade into one another when you switch. With Reduce Motion on, they change immediately and the particles stay in place.

While recording, click the signal to choose **Raw**, **Clean** or **Elevated** for this take. Elevated uses your Elevate profile. Click a wedge or press **R**, **C** or **E**. You can also use the arrow keys and Enter. Click outside or press Escape to keep the current choice. Reopen the fan to see the check mark beside your choice. Your saved default stays the same.

On macOS and Linux, drag the signal at least six logical pixels while recording
text to move it. A shorter gesture opens the fan on release. The centre is
saved in `hud-position.json` in Cantrip's application data directory, not
synced between machines. The position is constrained to the current display.
Run `cantrip hud reset` to use the configured edge again on the next recording.

The picker is for text dictation. It stays closed during processing and on the input-free XWayland fallback used by GNOME.

If something goes wrong, look for a separate notice. Check History for recoverable recordings. Neither style displays words or timers, even on long takes.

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

Clean and Elevate quote your words for editing, even when you customize the instructions. The editor can correct names, spelling and wording. Cantrip does not compare the words or numbers to decide whether to accept the result. Check important details yourself. Empty responses, obvious assistant commentary and output longer than four times the original section are treated as generation failures. If a provider fails, sends an empty or malformed response, or reports that it stopped early, Cantrip gives the next available editor the original section and the same instructions. If every editor fails, that section gets basic cleanup.

In the source build, a complete edit from a backup model finishes quietly. History shows the model used and the reason for switching. A partial edit or a fallback to basic cleanup still gets a warning.

In General, open **API keys** to check for a key spending limit after a 402 or 403. An OpenRouter 402 can mean the key cannot cover the maximum cost of a request, even if the account has credit. Cantrip requests room for each section and its reasoning level separately. For a **key spending limit**, check the key’s remaining allowance. For a **concurrent request budget**, wait for other requests to finish. [OpenRouter limits](https://openrouter.ai/docs/api-reference/limits) explains both.

Models can change meaning. Compare important details with the original transcript in History. Choose **Retry cleanup** to edit the saved text again without sending audio.

The [previous v3.8.1 download](https://github.com/misty-step/cantrip/releases/tag/v3.8.1) also checked wording and numbers. You may see **Kept your original numbers** or **Kept your original wording** on those takes. Version 3.8.2 leaves those judgments to the editor. Older `*.rejected-*.json` files contain private drafts. Cantrip never reuses them as successful edits or sends them to another model.


### Cloud fallback messages

A rate limit (429) means you can retry later or check your provider quota. For denied access (403), check model permissions and provider privacy settings. If Cantrip identifies a key spending limit, check that limit instead. A failed request can still leave a usable local result. Check History before dictating again.
