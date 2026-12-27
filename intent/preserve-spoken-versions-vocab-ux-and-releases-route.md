# Cantrip — Faithful Spoken Version & Vocabulary Preservation, Effortless Vocab UX, and `/releases/` Route Fix

## Promises

1. Keep spoken model names, version numbers and personal terms faithful across editing paths.
2. Manage file and desktop vocabulary together, including corrections.
3. Both spellings of the release index work and concrete tag links keep their destination.

## Why

1. **Spoken version downgrades & dropped domain terms:** When dictating current AI model names and product names — notably `"Sonnet 5.6"`, `"Opus 5.6"`, `"Gemini 4 Helium"`, `"Gemini 4 Neon"`, `"Gemini 4 Carbon"`, `"GPT-6.3 Astra"`, and studio/project vocabulary such as `"Supercortex"`, `"PitchRail"`, `"Proviso"`, `"Chrondle"`, `"Manaburn"`, `"Overmind"`, `"Moku"`, `"Maelstrom"`, `"LineJam"`, `"Parlor"`, `"Frantic"`, `"Scry"`, `"Persephone"`, and `"Mirrodin"` — Cantrip's post-processing silently downgrades `"Sonnet 5.6"` into historical `"Sonnet 3.5"` and drops or corrupts unfamiliar product terms.
2. **Split-brain & hidden vocabulary management:** Cantrip's General deck displays the combined count of terms from `~/.config/cantrip/config.toml` and desktop settings, yet the Vocabulary sheet only shows desktop settings terms, while the menu bar's quick-add `Vocabulary` menu is hidden behind a Labs flag. Managing personal terms and mishearing corrections feels split across hidden places instead of immediate and obvious.
3. **Broken `/releases/` trailing-slash route:** Visiting `https://cantrip.mistystep.io/releases/` currently redirects to `https://github.com/misty-step/cantrip/releases/tag/` (404 on GitHub) because the wildcard tag redirect captures the trailing slash, whereas `/releases` returns the live downloads page.

## Required Outcomes

1. **Faithfully Preserve Spoken Version Numbers, Model Names & Vocabulary Across All Editing Paths:**
   - Across every Cantrip cleanup and editing path (Clean, Elevate, cloud OpenRouter/Gemini editors, and on-device Apple Intelligence / Ollama / local fallback), treat spoken version numbers, numerals, release tags, model names, and personal vocabulary entries as ground truth from the speaker.
   - Never allow a cleanup model's older training priors to silently downgrade or "normalize" a spoken version number or product name (for example, `"Sonnet 5.6"` must stay `"Sonnet 5.6"` and never become `"Sonnet 3.5"`; `"Opus 5.6"`, `"Gemini 4 Helium"`, `"Gemini 4 Neon"`, `"Gemini 4 Carbon"`, and `"GPT-6.3 Astra"` must emerge intact).
   - Ensure personal vocabulary entries — including multi-word, dotted, and hyphenated terms — are honored consistently both before and after generative editing, and add grounded protection so an editor response that mutates a spoken version number or corrupts a canonical vocabulary term is caught rather than silently pasted.
   - Cover these exact spoken model/version and studio-vocabulary cases (including simulated model responses that attempt a `5.6` → `3.5` downgrade) with automated tests.

2. **Make Custom Vocabulary Easy, Unified & Obvious in Cantrip:**
   - Give speakers one clear, obvious place in Cantrip's desktop experience to inspect, add, edit, and remove custom vocabulary terms and "sounds like" mishearing replacements — surfacing both file-defined (`~/.config/cantrip/config.toml`) and desktop/account-synced terms cleanly without split-brain counts or hidden entries.
   - Make adding a missed word or opening Vocabulary fast and discoverable from the desktop app and menu bar by default (without requiring an opt-in Labs switch).
   - Preserve human-editable local config and encrypted multi-device account sync for vocabulary entries.

3. **Fix `https://cantrip.mistystep.io/releases/` 404 & Verify Live Site:**
   - Ensure `https://cantrip.mistystep.io/releases/` serves the live Releases page cleanly (200 or canonical redirect to `/releases`) while keeping tag redirects working for concrete tags such as `/releases/v3.8.2` or `/releases/v0.2.0`.
   - Deploy the site fix live to `https://cantrip.mistystep.io` after independent cold blind verification on desktop and mobile in both OS `prefers-color-scheme` Light and Dark appearances.

## Release & Signing Guardrails

- Never weaken or bypass macOS Developer ID signing, notarization, or verification guards, and never print raw secrets.
- Release `v0.2.0` is currently held at macOS signing because the `CANTRIP_TEAM` environment secret does not match the Developer ID certificate's team ID (likely `A56K8A636Z`). Merge the verified desktop fix cleanly to `master` and verify all CI/offline release checks pass; ship the `cantrip.mistystep.io` site fix live immediately, and only run signed desktop publication if `CANTRIP_TEAM` has already been updated by the owner (otherwise leave desktop release ready for the next patch tag once the owner updates `CANTRIP_TEAM`).
