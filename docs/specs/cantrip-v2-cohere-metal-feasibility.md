# Cantrip v2 Engineering Feasibility Brief: `cohere-metal`, `alignment_head`, Fricative-Aware VAD & Minimal Local-First Architecture

**Date:** 2026-12-25  
**Scope:** Primary-source technical assessment for Cantrip v2 (`sparks/cantrip-v2-simple-voice.md`, `captures/triage-ledger.md`) against Cantrip's live Rust/Swift codebase (`master` @ `acb7ee3`).  
**Primary Sources Verified:**
- `BradleyFarquharson/cohere-metal` (MIT, Swift + ~3,500 LOC Metal, verified `main` @ 2026-12-24)
- `CohereLabs/cohere-transcribe-2.0-nano` & `cohere-transcribe-2.0` (Apache-2.0, Hugging Face `config.json` + model card)
- `naklecha/caramel-2` (Apache-2.0, `caramel.py` + `cloudy.so/caramel`)
- `misty-step/supercortex` primary docs (read directly): `sparks/cantrip-v2-simple-voice.md`, `captures/triage-ledger.md`, `docs/research/radial-menus-and-tango-ux-spec.md` (Track J4)
- Cantrip codebase: `src/transcription/{models,definitions,artifacts,local_transcriber,gguf_session,speech_detector,pause_segmenter,model_benchmarks}.rs`, `src/dictation/release_tail.rs`, `src/meeting/{mcp.rs,mcp/everything.rs,speakers/diarize/mod.rs,speakers/diarize/resegment.rs,speakers/handoff.rs}`, `src/cantrip/config.rs`
- Studio prior evidence: [`research.mistystep.io/experiments/audio-transcription-model-eval.json`](https://research.mistystep.io/experiments/audio-transcription-model-eval.json) (2026-12-21, `N=24` clips), `misty-step/spellbook/evals`

---

## Executive Verdict

| Pillar | Verdict | What Cantrip Already Has | What Changes in Cantrip v2 |
| --- | --- | --- | --- |
| **1. `cohere-metal` (Pure-Metal Cohere Transcribe 2.0 Nano)** | **Adopt on macOS 26+ / iOS 26+ (opt-in accelerated backend; keep `transcribe-cpp` for Linux, Windows & macOS <26)** | Ships `CohereTranscribe2Nano` GGUF Q8_0 (503 MiB) via `transcribe-cpp 0.6.0` at **~110× RT** (M5 Ultra) / 31.3× RT (Ryzen Vulkan), 1.59% LibriSpeech test-clean WER. | Adds a **3.6× faster** Apple Silicon path (**397× RT / 16.1 ms median**, MIT) with an **8-bit 485 MB** tier (half GPU RAM, identical 1.82% WER) plus native `.verbatim`/`.clean` conditioning and shared iOS 26 support. Cannot replace `transcribe-cpp` cross-platform. |
| **2. `alignment_head` Timestamps & Diarization** | **Adopt via 8-bit / fp16 Nano (not 200 MB / 132 MB compact or ANE)** | `LiveDiarizer` (`resegment.rs`, `handoff.rs`) already consumes `entry_words: &[Vec<WordTiming>]` for CAM++ speaker splits; `transcribe-cpp` exposes coarse timestamps. | Wires `CohereAsrV2AlignmentHead` (layer-8 CTC + layer-18 dilated Conv1D) for **10 ms word start/end bounds**, per-word confidence scores, and ~15 ms local **forced alignment** (`Engine.align`) of edited/cloud transcripts back to audio. |
| **3. IPA Fricative-Aware VAD** | **Build lightweight pure-Rust dual-band DSP guard; do NOT adopt `Caramel-2` for VAD** | `Silero VAD v6.2` (`THRESHOLD=0.4`, `MIN_SPEECH_MS=160`) + broadband RMS `pause_segmenter.rs` (`+12 dB` margin) + `release_tail.rs` (60 ms quiet gate). | Primary-source check confirms `naklecha/caramel-2` is a **1.1B MLX TTS model**, not a VAD. However, Cantrip's RMS-only tail gate genuinely clips unvoiced fricatives (`/s, ʃ, f, θ, h/`). Add a ~40-LOC 2.5–7.5 kHz + ZCR onset/offset hangover guard inside `SpeechFrames`. |
| **4. Local Meeting-Notes MCP** | **Extend existing `cantrip mcp` (already 85% built)** | 13 `rmcp 3.5.1` tools across `src/meeting/mcp.rs` + `everything.rs`, stdio + authenticated loopback/tailnet HTTP (`127.0.0.1:47632`), `--read-only`. | Add structured `decisions[]` / `action_items[]` / `open_questions[]` fields, incremental `cantrip://notes/recent` resource for `supercortex` voice context, and prune legacy Hex keys from `set_setting`. |
| **5. Zero Settings Sprawl** | **Adopt strictly in UI; keep power knobs in TOML/CLI only** | `PostProcMode::{Raw, Clean, Elevate}` + `VocabularyConfig` + `CloudAccess` exist, but buried alongside ~35 inherited Hex toggles, 18 local model entries, prompt editors, and Labs. | Daily UX exposes **only** 3 modes (`Raw / Clean / Elevated`), **Custom Vocabulary**, and the mandatory `PRODUCT.md` local/cloud privacy boundary. |

---

## 1. Pure-Metal Cohere Transcribe 2.0 Nano (`cohere-metal`)

### 1.1 Primary-Source Ground Truth vs. Current Cantrip Baseline

Cantrip **already ships** `CohereLabs/cohere-transcribe-2.0-nano` and `cohere-transcribe-2.0` (`src/transcription/models.rs:86-88`, `src/transcription/definitions.rs:490-520`, `src/transcription/artifacts.rs:156-175`) via `handy-computer` Q8_0 GGUF conversions running inside `transcribe-cpp 0.6.0` (ggml Metal/Vulkan/CPU). Adopting `cohere-metal` is therefore **not** adding a new model family — it is replacing the **macOS 26+ / iOS 26+ inference runtime** with hand-written Metal kernels.

| Dimension | Current Cantrip (`transcribe-cpp` GGUF Q8_0) | `BradleyFarquharson/cohere-metal` (Standard Nano) | `cohere-metal` (8-bit Nano — **Recommended**) | `cohere-metal` (200 MB / 132 MB Compact) |
| --- | --- | --- | --- | --- |
| **License (code / weights)** | MIT / Apache-2.0 | **MIT** / Apache-2.0 | **MIT** / Apache-2.0 | **MIT** / Apache-2.0 |
| **Disk / GPU Memory** | 503 MiB GGUF (580 F32 + 335 Q8_0 tensors) | 913 MB file / 965 MB GPU | **485 MB file / 512 MB GPU** | 210 MB (254 MB GPU) / 132 MB (225 MB GPU) |
| **Speed (Apple Silicon)** | ~110× RT (M5 Ultra, 8.6 s clip, word timestamps) | **397× RT** verbatim / **421× RT** clean (M5 Pro, **16.1 ms median**, **34.0 ms p95**) | ~380–400× RT (fp16 tensor ops on q8 enc + q4 dec) | ~350× RT + 32-token speculative draft verification |
| **LibriSpeech `test-clean` / `test-other` WER** | 1.59% clean (CUDA batch 8, no timestamps; not yet measured on Mac in Cantrip) | **1.77%** verbatim / **1.82%** clean · **3.45%** other | **1.82%** clean · **3.47%** other | 1.84% / 3.56% (200 MB) · ~1.9% / ~3.9% (132 MB) |
| **10 ms `alignment_head` Word Timestamps** | Via `transcribe-cpp` (coarse/ggml overhead) | **Yes** (GPU heads + CPU DP aligner) | **Yes** (full layer-8 CTC + layer-18 boundary) | **No** (`EngineError.unsupported`) |
| **Native Clean vs. Verbatim Mode** | Single prompt path in GGUF | **Yes** (`.clean` drops fillers/false starts; `.verbatim` preserves exact speech) | **Yes** | **Yes** |
| **OS & Hardware Requirements** | macOS, Linux (Vulkan/CPU), Windows (Vulkan/CPU) | **macOS 26+ / iOS 26+ Apple Silicon only** (`EngineError.needsMacOS26` on macOS 15) | **macOS 26+ / iOS 26+ Apple Silicon only** | **macOS 26+ / iOS 26+ Apple Silicon only** |
| **Native Decoder Vocabulary Biasing** | No (only Parakeet TDT & Qwen3-ASR support vocab extensions in `gguf_session.rs:149-165`) | **No** (model architecture has no hotword prompt slot) | **No** | **No** |

### 1.2 Architectural Constraints & Traps Verified in Source

1. **Hard macOS 26 / iOS 26 Runtime Gate:** `Package.swift` declares `.macOS("15.0"), .iOS("18.0")` so apps can link cleanly, but `Engine()` throws `EngineError.needsMacOS26` on macOS 15 because the kernels rely on Metal 4 tensor operations (`apple9-*` for M3/M4, `apple10-*` for M5). M1/M2 Macs, macOS <26, Linux (Omarchy/Wayland), and Windows **must** fall back seamlessly to `transcribe-cpp` (`OfflineGgufSession`).
2. **No True Streaming (Pseudo-Streaming via Re-Read):** Cohere Transcribe 2.0 Nano is a non-causal FastConformer encoder-decoder (`24` encoder layers, `4` GQA decoder layers, `35 s` max window). `cohere-metal`'s `LiveTranscription.swift` achieves live typing by re-running the unfinished piece every `50 ms` and sealing chunks at `1.0 s` pauses (or `28 s` max). At ~15 ms per pass on M5 Pro, re-reading a growing 6 s clause feels instantaneous — and `CompactEngine+Draft.swift` verifies 32 previous tokens in parallel — **but** continuous re-reading on battery increases GPU wakeups; for long 30–45 min engineering briefs (`PRODUCT.md`), Cantrip should seal chunks at natural pauses (`pause_chunks.rs`) and only use live re-read when the HUD live-ticker is active.
3. **Neural Engine (`encoder.mlmodelc`) Trade-Off:** Opt-in Core ML ANE encoding cuts power ~25% (~0.05 Wh/hr), **but** is ~20% slower on short dictation clips, requires 3–6 min first-load ANE compilation + 730 MB extra disk, and **cannot output `h8`/`h18` intermediate activations needed by `alignment_head`**. Recommendation: **keep GPU Metal as the sole default**; ignore ANE for v2.
4. **Custom Vocabulary Gap (Critical for Studio Jargon):** Studio prior evidence ([`audio-transcription-model-eval.json`](https://research.mistystep.io/experiments/audio-transcription-model-eval.json)) proved that glossary hints lifted ElevenLabs Scribe v2 and Gemini Helium to **100% accuracy** across 20 proper nouns (*Manaburn, Mirrodin, PitchRail, DuckDB, LUFS*, etc.). Because `cohere-transcribe-2.0-nano` has **no** decoder vocabulary-biasing parameter, Cantrip v2 **must not** drop its two-layer vocabulary architecture:
   - **Layer 1 (All modes, including Raw, 0 ms):** Deterministic `VocabularyConfig` `sounds_like` phonetic/alias rules (`src/cantrip/vocabulary.rs`).
   - **Layer 2 (Clean / Elevated, plus confidence-flagged spans):** Pass `Engine.Transcript.wordConfidences` (per-word geometric mean token probability) alongside the user's vocabulary list to the editor pass so low-confidence spans matching a custom term are repaired without touching high-confidence prose.

### 1.3 Rust ↔ Swift Integration Paths

| Option | Mechanism | Latency / Memory | Engineering Complexity | Recommendation |
| --- | --- | --- | --- | --- |
| **A. Static Swift FFI (`libCohereMetal.a` + `@_cdecl`)** | Add `native/cohere_metal_bridge/` SwiftPM target exposing `cantrip_cohere_{open,transcribe,align,warmup,close}`; link via `build.rs` on `cfg(target_os = "macos")`; add direct SwiftPM package to `ios/Cantrip/`. | **0 ms IPC**, zero audio copy (`*const f32`), single process lifecycle inside `BackendSession::CohereMetal`. | Medium (Swift 6 toolchain in macOS CI + `build.rs` link flags; identical pattern to `ios/Cantrip/` & `macos/`). | **Ship target** for macOS 26+ & iOS 26+. |
| **B. Host-Spawned Sidecar (`cohere-metal serve`)** | Spawn `cohere-metal serve --port <ephemeral>` as a direct child process following `docs/specs/local-transcription-service.md`; call `POST /v1/audio/transcriptions`, `/v1/audio/align`, `/v1/warmup`. | +1–3 ms loopback HTTP/WAV framing; separate RSS process. | **Very low** (1 day, zero Rust build-system churn). | **Use first for Try 1 & Try 2 benchmarks**; replace with Option A only if Try 1 clears the go/no-go gate. |
| **C. Port MSL Kernels to Rust `wgpu` / WGSL** | Rewrite 3,500 LOC Metal 4 kernels in WGSL (`wgpu 30`). | Unproven; `wgpu` lacks Metal 4 `simdgroup_matrix` / tensor-op intrinsics. | Very high + permanent fork drift. | **Reject.** |

---

## 2. `alignment_head` Timestamps & Diarization Integration

### 2.1 How `CohereAsrV2AlignmentHead` Works (Verified in `config.json` & `AlignmentHeads.swift`)

Cohere Transcribe 2.0 Nano attaches two small auxiliary heads directly onto intermediate FastConformer encoder blocks, sharing the exact encoder pass that produces the transcript:
1. **CTC Word-Timestamp Head (`word_timestamp_layer = 8`):** Projects `h8` (`dim = 768`, 80 ms frame stride) over `14,965` CTC classes to anchor each decoded word token to an approximate 80 ms region.
2. **Dilated Conv1D Word-Boundary Head (`word_boundary_layer = 18` on Nano, `24` on 2.15B):** Fuses upsampled `h18` with raw 128-bin log-Mel features through 4 dilated residual blocks (`hidden = 256`, `kernel = 5`, `dilations = [1, 2, 4, 8]`) to emit `(start, end)` boundary logits at **10 ms spectrogram resolution**.

**Mandatory Implementation Caveat (Released Weights Quirk):** As documented in `cohere-metal`'s README and verified in `AlignmentHeads.swift`, row `8834` (`"διαίτε"`) of `aux_ctc.heads.8` has L2 norm `506` vs. median `121`, beating the next token by +635 logits on every frame. Forced alignment against the decoded transcript is completely unaffected (the outlier shifts all target tokens identically), **but Cantrip must never decode raw CTC argmax from `aux_ctc.heads.8` for streaming partials or VAD.**

### 2.2 Wiring into Cantrip's Existing Meeting Diarizer (`src/meeting/speakers/`)

Cantrip **already** implements pure-Rust cross-platform audio-only speaker diarization (`LiveDiarizer` in `src/meeting/speakers/diarize/mod.rs`, `resegment.rs`, `handoff.rs`) using `CampPlus` voiceprint embeddings over `<meeting>/system.wav`. Critically:
- `handoff.rs:44-80` and `resegment.rs:36-70` **already accept `entry_words: &[Vec<WordTiming>]`** to choose clean bimodal handoff cut points between remote speakers (`PUNCT_CUT_BONUS_MS = 250`, `MIN_SPLIT_ENTRY_MS = 1_400`, `MIN_SPLIT_HALF_MS = 600`).
- When native word timings are coarse or missing, `handoff.rs` falls back to uniform character-ratio interpolation — which misplaces speaker boundaries whenever one participant pauses or talks faster.

**Three concrete upgrades unlocked by `cohere-metal` 8-bit Nano (`485 MB`):**
1. **10 ms `WordTiming` Feed:** Map `Engine.Word { text, start, end }` directly into `crate::meeting::entry::WordTiming { start_ms, end_ms, text }` inside `BackendSession::CohereMetal`, giving `resegment_entries` 10 ms precision on every meeting chunk with negligible extra compute (reuses the encoder pass).
2. **Local Forced Alignment for Cloud & Edited Transcripts (`Engine.align`):** When a user uses Cloud transcription (e.g., Gemini Transcribe or Scribe v2) or runs Clean/Elevate editing on a long take, Cantrip can locally force-align the final text back onto the saved 16 kHz WAV in 35 s windows (~15 ms/window) — giving pixel-accurate audio scrubbing and speaker-split alignment even for cloud providers that omit word timestamps.
3. **Model-Tier Guardrail:** Enforce that `CohereMetal` uses the **485 MB 8-bit Nano** (or 913 MB fp16 Nano) whenever meetings or word timestamps are enabled, because the 200 MB / 132 MB compact exports omit `alignment_head` weights.

---

## 3. IPA Fricative-Aware VAD (Honest Caramel-2 Audit & Pure-Rust DSP Design)

### 3.1 Primary-Source Fact-Check on `X:2133038101308305508` (`Caramel-2`)

Inspecting `github.com/naklecha/caramel-2` (`caramel.py`, `README.md`, `cloudy.so/caramel`) directly confirms:
- **Caramel-2 is a 1.1B-parameter Apache-2.0 MLX Text-to-Speech (TTS) model**, not a VAD or speech recognizer.
- Its `caramel.py` (`_score_candidates`, lines 488–560) ranks multiple generated TTS takes using: (1) 80–3400 Hz autocorrelation HNR & creaky vocal-fry penalty (`lag > sr/79`), (2) 150–3400 Hz pause-gap bleed penalty, (3) latent speaker-timbre cosine similarity, and (4) duration consensus — plus inline text pause tags (`<p:200/500/900>`).
- **There is no IPA fricative-aware VAD module inside Caramel-2 to import.** (Caramel-2 *could* later serve as a zero-cost local synthetic test-speech generator on Macs for Cantrip ASR/VAD regression suites with realistic breaths, stutters, and hesitations — a secondary test-harness benefit, not a runtime dependency.)

### 3.2 Why Fricative-Aware VAD Still Solves a Real Bug in Cantrip

Auditing Cantrip's actual capture-gating code reveals **two specific blind spots** on unvoiced consonants (IPA fricatives `/s, ʃ, f, θ, h/` and aspirated plosive releases `/t, k, p/`):
1. **`src/transcription/pause_segmenter.rs` (`SpeechFrames`):** Classifies 20 ms frames strictly on **broadband RMS energy** (`≥ +12 dB` above adaptive floor, `≥ -55 dBFS`; `quiet` = `≤ +4 dB` above floor or `< -70 dBFS`). Unvoiced fricatives carry **15–25 dB less total RMS power** than vowels, concentrating almost all energy in **2.5–7.5 kHz**. Broadband RMS routinely labels trailing plural `-s` (*"commits"* → *"commit"*), *"fifth"*, *"push"*, *"path"* as `quiet`.
2. **`src/dictation/release_tail.rs` (`QUIET_BEFORE_RELEASE = 3` frames = 60 ms):** Because the tail-trimming loop trusts `FrameLevel::quiet` from `SpeechFrames`, a speaker who releases the push-to-talk key immediately after a soft trailing fricative can lose the last phoneme before the audio reaches ASR. Meanwhile, `src/transcription/speech_detector.rs` (`Silero VAD v6.2`, `MIN_SPEECH_MS = 160`, `THRESHOLD = 0.4`) only gates whole-clip discard (`contains_speech`), not fine onset/offset boundary preservation.

### 3.3 Proposed Pure-Rust Dual-Band Fricative Guard (Zero Extra Model Weights)

Instead of shipping a second neural VAD model (extra RAM, cross-platform runtime complexity), add a ~40-line deterministic DSP guard inside `SpeechFrames` (`src/transcription/pause_segmenter.rs`):
- Compute two cheap features per 20 ms frame (`320` samples @ 16 kHz, `< 0.02 ms` CPU):
  1. **High-band RMS (`E_hi`, 2.5–7.5 kHz)** via a 2nd-order Butterworth high-pass biquad (`fc = 2500 Hz`), tracked against its own slow adaptive high-band noise floor (`floor_hi_db`).
  2. **Zero-Crossing Rate (`ZCR`):** Unvoiced sibilants/fricatives exhibit `ZCR ∈ [0.25, 0.70]` vs. `< 0.15` for vowels and low-frequency room rumble.
- **State-Machine Rule (Zero False-Wake Guarantee):**
  - A frame is `fricative_tail` iff `(E_hi - floor_hi_db >= 6.0 dB) && (ZCR >= 0.25) && (E_hi / E_total >= 0.45)`.
  - **`fricative_tail` NEVER triggers speech on its own** (so HVAC hiss, fan noise, or mechanical key clicks cannot wake or keep a silent take alive).
  - It **only** suppresses `FrameLevel::quiet` for up to **120 ms** immediately adjacent to a broadband `speech` frame (onset pre-roll and offset tail in `release_tail.rs` and `pause_segmenter.rs`).

---

## 4. Local Meeting-Notes MCP & Zero Settings Sprawl (Cantrip v2 Surface)

### 4.1 Audit of Existing `cantrip mcp` (`src/meeting/mcp.rs` & `everything.rs`)

Cantrip already ships a production-grade `rmcp 3.5.1` MCP server (`cantrip mcp` over stdio; `127.0.0.1:47632` authenticated HTTP for remote/tailnet agents via `cantrip agents add`), exposing **13 tools**:
- **Meetings:** `list_meetings`, `search_transcripts`, `get_transcript` (supports `meeting_id: "live"`), `get_meeting_notes`, `get_chapters`
- **Unified Notes & Audio:** `find_notes`, `get_note`, `get_recording`
- **Vocabulary & Settings:** `list_vocabulary`, `add_vocabulary`, `remove_vocabulary`, `get_settings`, `set_setting` (`--read-only` strips the 3 mutating tools)

### 4.2 Focused Gaps to Close for Cantrip v2 + `supercortex` Voice Context

1. **Structured Decisions & Action Items:** `get_meeting_notes` currently returns freeform stored Markdown notes (`notes_file.rs`). Add a strict JSON envelope alongside the Markdown body (`summary`, `decisions[]`, `action_items[{owner, task, timestamp_ms}]`, `open_questions[]`, `participants[]`, `source_model`) so `supercortex` and coding agents ingest structured meeting outcomes without re-parsing prose.
2. **Incremental Voice-Context Resource & Cursor:** Expose `cantrip://notes/recent` and a `since_seq` / `cursor` parameter on `find_notes` so `supercortex` voice-context ingestion pulls only new dictations and meetings since the last sync, honoring `PRODUCT.md`'s untrusted-data boundary (already enforced in `mcp.rs:34` `INSTRUCTIONS`).
3. **Enforce Zero Settings Sprawl Across Both UI & MCP (`sparks/cantrip-v2-simple-voice.md`):**
   - **Primary UI Surface (Only 2 Daily Controls + 1 Privacy Switch):**
     1. **Output Mode (3-wedge radial / hotkey):**
        - **Raw** — `cohere-metal` `.verbatim` + deterministic custom-vocabulary aliases (~16 ms local, zero LLM).
        - **Clean** — `cohere-metal` `.clean` (drops fillers/false starts natively) + optional lightweight grammar/vocabulary pass.
        - **Elevated** — tightens prose for specs, messages, and email without generic AI tone.
     2. **Custom Vocabulary** — single searchable chip list (`term` + optional `sounds_like` aliases), synced across devices and editable via `add_vocabulary` / `remove_vocabulary`.
     3. **Local / Cloud Boundary (`PRODUCT.md` custody contract)** — keep the binary local-only vs. cloud-allowed permission visible so users always know where audio/text go without exposing 18 local model cards, prompt template textareas, reasoning-effort dropdowns, or 12-tab preferences chrome.
   - **MCP `set_setting` Pruning:** Restrict v2 `set_setting` allow-list to `{output_mode, cloud_access, hotkey}` so agents cannot mutate buried legacy Hex keys. Keep advanced overrides (model selection, custom prompt overrides, `hex.config.ts`) exclusively in `~/.config/cantrip/config.toml` / CLI for power debugging.

---

### 4.3 Radial Mode-Picker Contract (`radial-menus-and-tango-ux-spec.md` · Track J4)

Cantrip v2's 3-wedge mode picker (`Raw` / `Clean` / `Elevated`) reuses Misty Step's shared Track J4 hold-to-flick recognizer so muscle memory transfers directly from Overmind Judge and Scry:

| Parameter | Cantrip v2 Baseline (Track J4) | Behavior |
| --- | --- | --- |
| **Activation** | Hotkey chord (`M` / double-Option), right-click, HUD click, or 260 ms mouse hold (≤ 8 px drift) | Stationary hold or hotkey opens without stealing editor focus. |
| **Dead zone (inclusive)** | `r ≤ 16 CSS px` | Neutral zone; releasing inside without crossing a wedge opens **Tap Mode**; crossing a wedge then returning inside cancels cleanly. |
| **Primary commit / Quick flick** | `r ≥ 36 px` (steady) or `r ≥ 24 px` with outward radial velocity `≥ 0.55 px/ms` (trailing 60 ms, fresh ≤ 50 ms) | Stale or purely tangential velocity never triggers an accidental switch. |
| **Angular hysteresis** | `+8°` margin past sector boundary, confirmed on **2 consecutive samples or 24 ms** | Eliminates flicker when brushing the boundary between `Raw`, `Clean`, and `Elevated`. |
| **Edge safety & Accessibility** | Edge-clamped arcs (`180°` top-notch fan, `150°` bottom arc, `90°` corner fan) + `R / C / E` single-key + `Esc` + Reduce Motion | Every mode remains reachable via one keystroke, single tap, or screen reader regardless of pointer position. |

*(Note: `captures/triage-ledger.md` also flags `Muse Glimmer 1.5 30B` (`X:2134033542409601057`) as a candidate for offline Clean/Elevated cleanup when cloud editing is withheld; evaluate it only if Try 4 below shows native `cohere-metal .clean` + vocabulary aliases falls short of the 80% blind preference bar.)*

---

## 5. Falsifiable Validation & Experiment Plan

Per Misty Step experimental discipline (`research.mistystep.io`, `misty-step/spellbook/evals`), we omit every experiment whose outcome is already known (e.g., re-running LibriSpeech test-clean on PyTorch vs. `cohere-metal`, or testing Scribe v2 glossary hints) and list **only** tries that answer a genuine unknown and flip a concrete engineering decision.

| Try | What Is Already Known | What This Try Tells Us That Nobody Knows Yet | What Changes With the Answer |
| --- | --- | --- | --- |
| **T1: `cohere-metal` 8-bit Sidecar vs. `transcribe-cpp` Q8_0 on Studio Corpus** | `cohere-metal` hits 397× RT / 1.82% on M5 Pro LibriSpeech; `transcribe-cpp` Q8_0 hits ~110× RT on M5 Ultra; Scribe v2 + hints hits 100% on our 20 studio terms (`audio-transcription-model-eval.json`). | Real wall-clock p50/p95 latency, RSS/VRAM footprint, and **20-term studio-jargon accuracy** of `cohere-metal` 8-bit (`485 MB`) + Cantrip's `VocabularyConfig` alias pass on actual MacBook hardware (M3/M4/M5) and real human mic clips (not synthetic ElevenLabs TTS). | **If** p95 speedup ≥ 2.5× over `transcribe-cpp` AND `cohere-metal + vocab aliases` reaches ≥ 95% exact studio-term accuracy (or ≥ 98% with Clean pass): build **Option A (`libCohereMetal.a` FFI)** for macOS 26+ / iOS 26+. **If** jargon accuracy collapses < 85% despite aliases: keep `cohere-metal` for latency-critical local backup / Raw, and keep cloud Scribe v2 / Helium as default when cloud audio is enabled. |
| **T2: `alignment_head` 10 ms Bounds in `LiveDiarizer` Replay** | `cohere-metal` emits 10 ms word bounds from `AlignmentHeads.swift`; Cantrip's `handoff.rs` & `resegment.rs` already accept `Vec<WordTiming>`. | Whether swapping `transcribe-cpp` timestamps for `cohere-metal`'s 10 ms `alignment_head` bounds measurably reduces bimodal handoff cut error and speaker-attribution DER on Cantrip's recorded multi-speaker replay fixtures (`meeting/live_replay_tests.rs`, `echo_replay_tests.rs`). | **If** handoff boundary error drops ≥ 20% or speaker DER improves ≥ 2.0 pts within live latency budgets: lock Cantrip's macOS 26+ meeting engine to the **485 MB 8-bit Nano** (which retains alignment heads) and add local `Engine.align` for cloud meetings. **If** improvement < 5%: allow the 200 MB compact model for low-RAM machines and skip `Engine.align` wiring. |
| **T3: Dual-Band Fricative Guard in `release_tail.rs` / `pause_segmenter.rs`** | Broadband RMS (`+12 dB`) and Silero v6.2 (`160 ms`) clip soft unvoiced endings; high-band energy + ZCR separates fricatives from silence in theory. | Exact **trailing-fricative recovery rate** vs. **false-extension / keyboard-tick rate** on 50 real close-mic recordings ending in `/s, ʃ, f, θ, t, k/` released immediately after speaking, plus 10 minutes of noisy desk/typing silence. | **If** trailing-phoneme drops fall ≥ 50% while adding < 40 ms median tail latency and < 1% false extensions: merge the 40-LOC DSP guard into `SpeechFrames` across all OSes. **If** typing/HVAC triggers > 2% false extensions: narrow the guard exclusively to `release_tail.rs` (post-key-release only, never open-mic segmentation). |
| **T4: Native `cohere-metal .clean` vs. Cloud LLM Clean Mode (Blind Pairwise Eval)** | `cohere-metal` natively supports `.clean` (drops fillers & false starts at 399× RT, 0 tokens); Cantrip currently calls an OpenRouter LLM for Clean mode. | On 20 real 1–10 min engineering dictations (blind A/B judged by Phaedrus + automated term-preservation check), whether `cohere-metal .clean` + deterministic vocab aliases matches or beats Cantrip's current LLM Clean pass. | **If** local `.clean` + aliases wins or ties ≥ 80% of blind pairs: **make Clean mode 100% local (~20 ms instant, $0/hr)** by default, reserving cloud LLM calls exclusively for **Elevated** mode. **If** < 80%: keep Clean on lightweight LLM rewrite and use `.clean` strictly as the instant offline fallback. |

---

## 6. Phased Implementation Sequence (After T1–T4 Clear)

1. **Phase 0 (Validation — 2 days, no build-system risk):** Run T1–T4 using `cohere-metal serve` (Option B) on a MacBook Pro + Cantrip's existing replay fixtures and 20-term studio corpus; publish results to `research.mistystep.io`.
2. **Phase 1 (DSP & MCP — 3 days, cross-platform):** Ship the pure-Rust dual-band fricative tail guard in `src/transcription/pause_segmenter.rs` / `release_tail.rs` (if T3 passes) and structured decisions/action-items + cursor sync in `src/meeting/mcp.rs`.
3. **Phase 2 (macOS 26+ & iOS 26+ Pure-Metal Backend — 1 week):** Add `BackendSession::CohereMetal` via static Swift bridge (`libCohereMetal.a` + `@_cdecl`), default to 485 MB 8-bit Nano on Apple Silicon macOS 26+, feed 10 ms `WordTiming` directly into `LiveDiarizer`, and share the exact SwiftPM package with `ios/Cantrip/`.
4. **Phase 3 (Cantrip v2 Minimal HUD & Zero-Sprawl Surface — 1 week):** Implement Phaedrus's chosen HUD + 3-wedge radial mode-picker direction from [`design/cantrip-v2-hud-studio/index.html`](../../design/cantrip-v2-hud-studio/index.html) inside `src/rune_hud/` (keeping `Raw / Clean / Elevated` + Custom Vocabulary as the sole daily controls).
