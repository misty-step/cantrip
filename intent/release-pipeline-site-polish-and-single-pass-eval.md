# Desktop Release Pipeline, Site Polish, and Single-Pass Post-Processing Eval

## Promises

1. Make signed desktop downloads traceable to the checked master revision.
2. Keep the hero and signature fluid, legible in both themes and still with reduced motion.
3. Compare full-context editing against chunking on identical long takes before changing the safety limits.

## Why
1. All devices (`serenity`, `nassau` on macOS and `mirrodin` on Linux) need signed, downloadable desktop releases (`v3.9.0+`, aligned cleanly with the live repo release line; note `Cargo.toml` currently reads `3.8.2` while live tags have reached `v3.11.0`) before cross-account sync pairing can be tested end to end. `.github/workflows/release.yml` still carries legacy Hex/Anomaly `dev` branch and AWS OIDC scaffolding.
2. `https://cantrip.mistystep.io` feels sluggish in the hero animation, carries a weak Pause button, and needs a proper animated signature footer with Terms of Service, Privacy, and Contact links.
3. Cloud post-processing in `src/cantrip/postproc/long_form.rs` still slices long transcripts at `WINDOW_BYTES = 4096`. Before removing that scaffolding, run a controlled paired experiment comparing single-pass full-context cloud post-processing against legacy 4 KiB chunking.

## User Stories
1. **Signed Desktop Releases:** As a Cantrip user on macOS (Apple Silicon / universal as supported) or Linux, I can download and install a signed, checksummed `v3.9.0+` desktop build produced from `master` by `.github/workflows/release.yml`. Surface any missing repository/signing secrets honestly in the run summary — never fabricate signatures or hardcode secrets.
2. **Smooth Site Experience:** As a visitor on `https://cantrip.mistystep.io` (desktop `1280px` and phone `390px`, OS `prefers-color-scheme` Light and Dark):
   - The hero animation runs smoothly and crisply with zero laggy stutter (and respects `prefers-reduced-motion: reduce`).
   - The weak Pause button is removed.
   - A delightful animated signature footer anchors the bottom of the page with clear working links to Terms of Service, Privacy, and Contact.
3. **Single-Pass Post-Processing Experiment:** As a user dictating long takes, my transcript is edited coherently with low latency and zero dropped words or silent truncation. Run a paired Boat evaluation comparing single-pass full-context cloud post-processing vs legacy `WINDOW_BYTES = 4096` chunking in `src/cantrip/postproc/long_form.rs` across realistic long-form fixtures (topic/paragraph transitions, dense identifiers, non-Latin/mixed speech, and very long takes near model context/output limits). Measure coherence, fidelity (no dropped/duplicated words), latency, and failure fallback behavior. If single-pass wins cleanly without hurting long-take safety (`intent/long-takes.md`), subtract the legacy 4 KiB chunking; otherwise retain only the justified ceiling and publish the measured comparison evidence.

## Scope & Constraints
- Keep this run tightly scoped to the three items above (do not rework the Matrix dictation overlay here).
- Do not bypass signing, leak secrets, or weaken `intent/long-takes.md` crash-resumability or error handling.
- Ensure `cantrip.mistystep.io` defaults to OS `prefers-color-scheme`, reacts live to system theme changes, and supports complete Light and Dark themes.
- Refresh shared studio packages cleanly if modified.

## Acceptance Criteria
- `.github/workflows/release.yml` (and any referenced `.github/release/` scripts) are cleanly adapted to Misty Step's `misty-step/cantrip` `master` branch for macOS and Linux signed desktop releases, with workflow syntax validated and any missing external signing secrets explicitly listed.
- Live `https://cantrip.mistystep.io` verified independently by a fresh-context reviewer on desktop (`1280px`) and phone (`390px`) in Light and Dark themes: smooth hero animation, Pause button gone, animated signature footer live with working ToS/Privacy/Contact links.
- Paired single-pass vs `WINDOW_BYTES = 4096` eval artifact published to Overmind artifacts with clear quantitative metrics and qualitative verdict, and `long_form.rs` simplified if single-pass wins cleanly.
