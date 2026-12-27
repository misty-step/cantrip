# Dynamic Provider Capabilities, Graceful Fallback & Inline Cleanup Reasoning Effort

## Promises

1. Offer reasoning effort beside the chosen cleanup model only when the provider supports it.
2. Keep dictation usable with a cold, unavailable or changed model catalog.

## Why
Hardcoding model slugs like `google/gemini-3.8-flash` as defaults or maintaining brittle per-model allowlists for audio and reasoning capabilities breaks the moment providers deprecate, rename, or launch models—and burying Cleanup Reasoning Effort far from the Cleanup model picker forces unnecessary hunting in Settings. Follow the Bitter Lesson: derive capabilities directly from live provider metadata, fail/recover gracefully when any saved model disappears or returns 404, and place reasoning effort right beside the model it controls.

## User Stories & Business Rules

### 1. Derive Audio & Reasoning Capabilities Dynamically from Live Provider Metadata
- **Zero hardcoded `google/gemini-3.8-flash` default or brittle per-model allowlists:** Remove hardcoded `google/gemini-3.8-flash` defaults and static per-model family allowlists (e.g., hardcoded Gemini/OpenRouter slug tables for reasoning levels or audio support) across config, discovery, and post-processing.
- **Live catalog-driven capability detection:** Query live provider model metadata (OpenRouter `/api/v1/models` / account-filtered catalog `input_modalities`, `supported_parameters` such as `reasoning` / `include_reasoning`, and Google AI Studio `list-models` metadata/thinking capabilities) to determine:
  - Which models accept audio input for Speech/Transcription.
  - Which Cleanup/Elevate models support reasoning effort controls and which effort levels are valid.
- **Graceful offline/cold-start behavior:** When offline or before the live catalog loads, avoid inventing stale hardcoded slugs—preserve the user’s saved choice (or prompt/select cleanly once metadata arrives) and never crash or lock out valid new models.

### 2. Graceful Generic Fallback When Any Saved Model Disappears or Returns HTTP 404
- **Never wedge dictation on a retired model:** If a saved Speech or Cleanup model disappears from the provider’s live catalog or returns HTTP 404 / model-not-found at runtime, Cantrip must gracefully recover without losing the user’s recording or silently failing:
  - Automatically fall back to an available capable model from the live provider catalog (or clean local/unmodified transcript fallback for cleanup) using a generic capability-based ranking rather than a brittle hardcoded fallback slug.
  - Surface a clear, plain-language, non-intrusive notice in Settings/Status explaining that the saved model was unavailable and offering a one-click update to a live compatible model.

### 3. Inline Cleanup Reasoning Effort Right Beside the Cleanup Model Picker
- **Co-located control:** Place the Cleanup Reasoning Effort selector **inline right beside the Cleanup model picker** in Settings (both Clean and Elevate profiles where applicable) so the user adjusts model and reasoning effort in one glance, not in a detached section.
- **Capability-aware visibility:** Show or enable the inline Reasoning Effort selector strictly when the chosen model’s live metadata indicates reasoning support (and cleanly hide or mark unsupported without layout shift when a non-reasoning model is selected).
- **House craft parity:** Full Light and Dark theme parity (OS `prefers-color-scheme` default), crisp alignment with zero overlap or horizontal overflow on desktop Settings and mobile/narrow views, `>= 44px` tap targets where applicable.

## Verification
- Unit & integration tests cover dynamic capability parsing from live-shaped OpenRouter and Google model catalog payloads (including brand-new unseen model slugs with zero code changes), graceful generic fallback on HTTP 404 / missing saved model, and removal of hardcoded `google/gemini-3.8-flash` defaults and static family allowlists.
- Run Rust checks (`cargo test`, clippy) and capture Light/Dark desktop Settings screenshots proving the Cleanup Reasoning Effort selector sits cleanly inline right beside the Cleanup model picker (for both a reasoning-capable model and a non-reasoning model).
- Pass independent blind review, merge cleanly to `master`, tag a new semver release, verify live site/release checks, and settle.
