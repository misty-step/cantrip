# Cantrip

Voice-to-text dictation instrument by [Misty Step](https://mistystep.io), designed for engineering workflows across macOS and Linux.

Cantrip pairs Google **`gemini-transcribe-1`** (~690 ms STT with custom domain vocabulary) with OpenRouter zero-data-retention (**ZDR**) post-processing (**`Clean`** on `openai/gpt-6.1-terra`, **`Elevate`** on `thinkingmachines/inkling-2-small`), deterministic Stage-1 transcript cleanup, and automatic failover across providers.

## Pipeline & Failover

```
Capture (Shortcut · Mic)
  └─> Transcribe (gemini-transcribe-1 ─failover─> OpenRouter Audio ─opt─> Local GGUF)
        └─> Post-process (Stage-1 deterministic ─> Clean / Elevate ─failover─> secondary LLM ─> Stage-1)
              └─> Deliver & History (preserves failed audio for one-click retry)
```

- Every OpenRouter request enforces `"provider": { "data_collection": "deny" }`.
- Post-processing validates outputs with strict mangle guards (no preamble/fences, preserves digits, guards Clean length/truncation) and recovers deterministically to Stage-1 on any error.
- Settings live cleanly in `~/.config/cantrip/config.toml` (with `CANTRIP_CONFIG` override), while runtime app data stays isolated under `<Application Support>/cantrip/` (macOS bundle ID `io.mistystep.cantrip`).

## Quick Start

### 1. API Keys

Never commit secrets to git or config files. Cantrip resolves keys from:

- **Gemini:** `GEMINI_API_KEY`, macOS Keychain service `cantrip-gemini-api-key`, `~/.config/cantrip/gemini-key`, or `secret-get gemini-api-key`.
- **OpenRouter:** `OPENROUTER_API_KEY`, macOS Keychain service `cantrip-openrouter-api-key`, `~/.config/openrouter-lane/key-mistystep`, `~/.config/cantrip/openrouter-key`, or `secret-get openrouter-mistystep`.

### 2. Initialize Config

```sh
cantrip cantrip config --init
# Edits ~/.config/cantrip/config.toml
```

### 3. Build & Install

**macOS (builds, signs if Developer ID is present, installs `/Applications/Cantrip.app` + `~/.local/bin/cantrip`):**

```sh
./scripts/install-cantrip.sh
```

**Linux (Ubuntu/Debian/Arch/Omarchy Wayland & X11):**

```sh
CANTRIP_BUILD=1 cargo build --locked --release --bin hex
# Or trigger `.github/workflows/build-cantrip.yml` to build in the cloud
```

### 4. CLI

```sh
cantrip status --json
cantrip cantrip transcribe sample.wav --postproc
cantrip cantrip postproc --mode clean "um deploy v2 dot 4 to 12 nodes"
```

## License & Attribution

Cantrip is released under the **[MIT License](LICENSE)**.

Cantrip is an independent fork originally derived from **[Hex](https://github.com/anomalyco/hex)** by **Christopher Langton** and **Anomaly**, and renders its native UI and HUD using **[Rune](https://github.com/anomalyco/rune)**. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for all compiled dependency and asset notices.
