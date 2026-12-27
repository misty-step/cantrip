<p align="center"><a href="https://cantrip.mistystep.io/"><img src="site/cantrip/currents.svg" width="68" alt=""></a></p>
<h1 align="center">Cantrip</h1>
<p align="center"><strong>Say it once.</strong> Dictate on macOS or Linux. Keep the audio, transcript and edits.</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/cantrip/horizon.png">
  <img src="site/cantrip/paper.png" width="100%" alt="Cantrip’s voice signal in vermilion, blue and gold dots">
</picture>

[Download for Mac](https://github.com/misty-step/cantrip/releases/download/v3.8.2/cantrip-v3.8.2-aarch64-apple-darwin.zip) · [Linux preview](https://github.com/misty-step/cantrip/releases/download/v3.8.2/cantrip-v3.8.2-x86_64-unknown-linux-gnu.tar.gz) · [v3.8.2 release notes](https://github.com/misty-step/cantrip/releases/tag/v3.8.2) · [Checksums](https://github.com/misty-step/cantrip/releases/download/v3.8.2/SHA256SUMS)

## Why Cantrip?

We like [Hex](https://github.com/anomalyco/hex). We forked it because we often talk for a long time and come back to the recording later.

Cantrip keeps the audio, transcript and edits on your computer by default, even after you clear History. Retry a failed edit from the saved transcript. Run both steps locally or choose separately which can use a cloud model.

[Try the demo](https://cantrip.mistystep.io/#demo) · [Compare dictation apps](https://cantrip.mistystep.io/compare) · [Recovery](#long-dictation-and-recovery) · [Documentation](docs/README.md)

## Install v3.8.2

Upgrading from 3.x keeps your settings and archive. **v0.2.0 and later are newer than every 3.x release**: 3.x carried the upstream Hex number, and Cantrip now uses its own. **Upgrading from v0.1.x?** Back up your recordings and settings before switching. The storage layout changed. [Installation and rollback](docs/cantrip-releases.md).

| Platform | Installation |
| --- | --- |
| [macOS 15+ on Apple silicon](docs/cantrip-desktop.md#mac) | Unzip the signed, notarized app and move it to Applications. Allow Microphone to record and Accessibility to paste. |
| [Linux x86-64 preview](docs/cantrip-desktop.md#linux) | Extract the archive and run `./cantrip`. Requires AVX2, a Vulkan driver and Ubuntu 24.04 or compatible. Tested on virtual X11 and Wayland desktops. |
| [iPhone](docs/cantrip-ios-plan.md) | iOS 26+ private preview with voice notes, Shortcuts, optional cloud models and Files copies. |
| Windows | No verified installer yet. |

## Inside the app

These screenshots show the current source. Customize Clean and Elevate with the [prompt editor and reasoning controls](docs/cantrip-desktop.md#customize-clean-and-elevate).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="tests/golden/rune-cantrip-settings-dark.png">
  <img src="tests/golden/rune-cantrip-settings-light.png" alt="General settings for dictation, cloud access and offline backup">
</picture>

Choose Stipple or Eddy in **General → More settings → Dictation overlay**. The [indicator](docs/cantrip-desktop.md#follow-a-dictation) shows the selected output in three colors, responds to speech, changes rhythm during transcription and flashes gold on delivery. Your words appear only in the destination, not beside the indicator.

<p align="center">
  <img src="tests/golden/rune-cantrip-recording-dark.png" width="48%" alt="Three waves of dots responding to speech">
  <img src="tests/golden/rune-cantrip-parts-editing-dark.png" width="48%" alt="Warm highlights during editing">
</p>

<details>
<summary>See how to retry an edit in History</summary>

![History with local cleanup preserved and a retry available](tests/golden/rune-cantrip-history-fallback-light.png)

</details>

<details>
<summary>Record a meeting and follow the transcript</summary>

On Mac, turn on [Meetings](docs/cantrip-meetings.md) to get a prompt when a call starts. Allow system audio to capture other people on the call. Check that everyone agrees before you record.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="tests/golden/rune-cantrip-meetings-dark.png">
  <img src="tests/golden/rune-cantrip-meetings-light.png" alt="A saved meeting with a summary, speakers and timestamps beside a live call">
</picture>

</details>

## Start

To build from source, install the [build dependencies](docs/cantrip-desktop.md) first. The Mac build requires Xcode 26 or later with the macOS 26 SDK and Metal toolchain. The app runs on macOS 15 or later.

Build the desktop executable with `cargo build --locked --release --bin cantrip`. On macOS, `./scripts/install-cantrip.sh --build-only` produces a signed, verified `target/app/Cantrip.app` without replacing a running installation. Run `python3 scripts/activate-cantrip.py` to install that exact build, or run the installer without flags to build and install together.

The installer waits for an idle listener check, refuses to interrupt active work, keeps the previous app under `~/Library/Application Support/Cantrip Backups/`, installs in Applications and links `~/.local/bin/cantrip`. To roll back, quit Cantrip, move the new app aside, restore the previous bundle as `/Applications/Cantrip.app` and point the CLI link at its original executable. Developer builds can use ad-hoc signing with `CANTRIP_CODESIGN_IDENTITY=-` on a clean machine. The installer rejects a signing team change on a signed installation. macOS may request new Accessibility or microphone permission when the executable changes.

Under **General → Cloud access**, turn on **Transcription** to let a cloud provider process dictation and meeting audio. Turn on **Editing** to let a cloud provider edit dictation transcripts. Both switches start off on new profiles. A cloud request can include vocabulary hints. Editing can also include window context if you enable it. OpenRouter requests specify data-collection denial.

Click the shortcut to change it. Choose **Raw** for the transcript, **Clean** for a light edit or **Elevate** for a rewrite. Open **More settings** to choose models, change microphones or copy a setup prompt for an agent. See [agent configuration](docs/cantrip-agents.md) and [meeting recording](docs/cantrip-meetings.md).

**Cantrip prepares local backups automatically.** In current source builds, Gemini Transcribe 1 falls back directly to local speech by default. An explicit OpenRouter Audio backup remains available on desktop. If the cloud editors fail, Cantrip tries an on-device editor. First setup can download large models. Before going offline, look for **Offline backup ready** in General. See [offline setup and limitations](docs/cantrip-desktop.md#offline-backup).

**Add or replace an API key** in **General → Cloud access → API keys**. Open [Google AI Studio](https://aistudio.google.com/apikey) or [OpenRouter](https://openrouter.ai/settings/keys), copy a personal API key, then choose **Paste and save** or **Paste and replace** for that provider. Saving keeps your cloud switches unchanged. See [where keys are stored and what the statuses mean](docs/cantrip-desktop.md#api-keys).

For manual configuration, keep keys out of Git and `config.toml`. A desktop app opened from Finder may have a different environment from your terminal.

| Provider | Environment variable | Keychain service | Optional private key file |
| --- | --- | --- | --- |
| Gemini | `GEMINI_API_KEY` | `cantrip-gemini-api-key` | `~/.config/cantrip/gemini-key` |
| OpenRouter | `OPENROUTER_API_KEY` | `cantrip-openrouter-api-key` | `~/.config/cantrip/openrouter-key` |

Requests prefer the environment, then the cached credential. On a cache miss Cantrip checks keys saved in Settings before the manual Keychain services above, optional credential helpers and private files. Older installations may have additional names in the [lookup order](src/cantrip/secrets.rs). Cantrip checks its own OpenRouter file before shared helpers and credentials. Keep any key file readable only by its owner.

To see what editing costs, run `cantrip cloud costs` or [save an offline report](docs/cli.md#cloud-costs). The report groups new cloud requests by mode, provider, model and take. A missing price means the provider did not report one.

General checks for a key without contacting the provider. In **More settings**, opening **Speech model** or **Cleanup model** then requests compatible models from Google and OpenRouter using the configured keys. Search stays on your device. Discovery sends no audio or transcript and makes no generation requests. A listed model can still fail at recording time because of access, billing or provider privacy restrictions. Keys supplied only by a helper such as 1Password may initially appear missing. A rejected key clears the matching cached value so the next attempt can read a correction. For an environment variable change, restart Cantrip with the new environment.

## Paste audio or text

On Mac, double-tap Option to record in your usual mode. For a different output, tap **both Option keys together** and choose Audio, Raw, Clean or Elevate. You can also start from **Dictation** in the menu bar.

During a hands-free take, tap both keys together to cycle. The choice applies to the whole take. Tap Option once to finish. Your default stays the same. Dedicated shortcuts in **General → More settings → Recording shortcuts** are optional.

| Output | What lands in the focused app |
| --- | --- |
| Audio file | A WAV attachment with the pauses and laughter intact. Cantrip skips recognition and editing. |
| Raw transcript | The words returned by the speech model, before cleanup. |
| Clean | Lightly edited text that keeps your wording. |
| Elevate | A rewrite for clarity. |

Use Audio file in a composer that accepts pasted files. Check the attachment before sending. For a previous take, select **History → Copy audio**. [File handling and clipboard behavior](docs/cantrip-desktop.md#recording-shortcuts)

## Use one account on Linux, Mac and iPhone

In the [private account beta](docs/cantrip-account.md), one account holds your shared keys, provider choices, preferences, vocabulary and notes. Every device is equal. Open Account on any of them to add another, and compare the codes before approving. Sharing provider keys and completed recordings are separate choices. Search incoming notes in History or on iPhone, copy the transcript or an edit, and download the original audio on request. Each device can remove any other. On desktop, run `cantrip account --help`.

Accounts need v0.2.0 or later on every device. See the [iPhone source preview](docs/cantrip-ios-plan.md) and [internal distribution guide](docs/cantrip-testflight.md).

## Cloud setup and commands

New profiles start on device. Choose whether speech recognition (including meetings) and dictation editing may use cloud models with `cantrip cloud access local`, `text`, `audio` or `both`. Existing profiles keep their settings. See [agent setup and vocabulary](docs/cantrip-agents.md) for permissions, previews and structured output.

```sh
cantrip cloud config --init
cantrip cloud access --json
cantrip cloud catalog
cantrip status --json
cantrip cloud prepare-offline --language en
cantrip cloud transcribe sample.wav --postproc
cantrip cloud postproc --mode clean "um deploy v2.4 to 12 nodes"
```

Cloud settings live in `~/.config/cantrip/config.toml` or `CANTRIP_CONFIG`. Initialization leaves existing files intact. Check the generated model and fallback choices before sending private work. Desktop model selection comes from General. The file's speech provider is the default for the cloud CLI. A valid config is required for automatic cloud editing. An empty model preference means **Automatic**. Cantrip checks the selected provider for a compatible model. In General, pick a specific model to keep using it. Set `post_processing.include_window_context = true` only to explicitly include app and window names.

`cantrip cloud catalog` reports compatible speech and cleanup model counts or an error for each provider. It reads [Google's model catalog](https://aistudio.google.com/api-reference/models/list-models) and [OpenRouter's account-filtered catalog](https://openrouter.ai/docs/api/api-reference/models/list-models-filtered-by-user-provider-preferences-privacy-settings-and-guardrails). Set `CANTRIP_OFFLINE=1` to skip cloud requests.

The speech picker saves Google's model in `transcription.model` and the OpenRouter model in `transcription.openrouter_model`. Choose an editor separately for Clean and Elevate. In `[post_processing]`, `clean_selection` and `elevate_selection` override their respective profiles. Clear a selection to follow the profile again. An editing ID starting with `gemini:` sends text directly to Google and stays with Google or falls back on your device. An unprefixed editing ID routes through OpenRouter and can use the configured OpenRouter backup.

## Long dictation and recovery

Desktop capture auto-finishes at two hours. Audio requests use quiet cuts up to four minutes apart. The editor splits long text into ordered sections of up to 4 KiB. Up to three independent requests run in a batch. Both cloud editing attempts get a length-based deadline and output budget. Older six-second settings are treated as a lower bound with a minimum base of twelve seconds plus generation time. Each failed section gets a separate local attempt. If every editor fails, Cantrip keeps basic cleanup for that section.

**Review important edits.** Clean and Elevate ask the model to leave your requests as requests. The desktop app keeps your words if the result looks unrelated. A model can change a number, name or decision. In History, choose **Retry cleanup** to send the saved text alone, compare the result and explicitly replace it. Use **Transcribe again** for a recognition error.

**The local archive keeps new intentional recordings indefinitely by default.** On macOS it lives in `~/Library/Application Support/cantrip/archive/`. On other systems use the archive folder inside Cantrip's application data directory. General offers a shortcut. Allow about 115 MB per recorded hour plus text and checkpoints. Back up this folder to protect against device failure. The app cannot recover audio that never reached storage.

Each take has a playable `audio.wav` at 16 kHz mono, checkpoints, and as processing completes, `raw.txt`, `processed.txt`, `final.txt` and a processing record. The `captured` marker records a completed audio write. An interrupted take can contain only the last durable audio prefix. This command recovers available audio and reuses matching verified sections from local and cloud models.

```sh
cantrip cloud transcribe "/path/to/archive/TAKE/audio.wav" --resume --postproc
```

Resume can send uncached sections to the configured cloud services. It writes a separate result directory and keeps originals. History retries are saved separately under `archive/retries`. On first use with Forever retention, Cantrip imports remaining earlier History entries into the archive. Previously discarded data cannot be recovered.

History remains a bounded recent index. Its retention setting in `settings.json` controls the index. The old TOML `history_retention` field has no effect. Clearing History, removing an entry or reaching its size limits leaves the independent archive intact. To remove all copies, delete the History entry and its archive folder and any retries. To disable new archives, set `keep_audio = false` in the TOML `[recording]` section. Disable the separate Keep recordings lab as well to prevent History-only WAVs. Set History retention to Off to stop recording History text.

## Verification

[Voice-to-code benchmark](eval/voice-to-code/README.md) · One take, four isolated coding agents. Compare Audio, Raw, Clean and Elevate by reviewing the work each agent produces.

[Product and intents](PRODUCT.md) · [Visual design](intent/design/DESIGN.md) · [Developer guide](AGENTS.md) · [Verification report](docs/cantrip-verification.md) · [Preview the website](site/README.md)

```sh
./scripts/check cantrip
./scripts/check history::tests dictation::processor
python3 scripts/check-cantrip-archive.py target/app/Cantrip.app/Contents/MacOS/Cantrip
python3 scripts/check-cantrip-offline.py target/app/Cantrip.app/Contents/MacOS/Cantrip --editor
cargo run -- app -- --snap /tmp/cantrip-settings.png --scene cantrip-settings --theme dark
```

Use synthetic data. The macOS offline check needs [prepared models](docs/cantrip-verification.md#exercise-installed-models-on-macos). The [quality intent](intent/quality.md) defines the additional release exercises. The Cargo package and legacy build target retain the upstream name for compatibility. The installed command is `cantrip`.

## License & Attribution

Cantrip is released under the **[MIT License](LICENSE)**.

Cantrip is an independent fork originally derived from **[Hex](https://github.com/anomalyco/hex)** by **Christopher Langton** and **Anomaly**, and renders its native UI and HUD using **[Rune](https://github.com/anomalyco/rune)**. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for all compiled dependency and asset notices.
