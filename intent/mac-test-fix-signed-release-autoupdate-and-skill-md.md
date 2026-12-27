# Mac Test Fix, Signed Desktop Release, Auto-Update Audit & Canonical `SKILL.md`

## Promises

1. Ship verifiable Mac and Linux packages only after the platform checks pass.
2. Report the actual update path on each platform.
3. An agent can operate Cantrip using the checked commands in SKILL.md.

## Why
Run `f123dfc5` deployed the smoother `cantrip.mistystep.io` site and guarded release workflow, and verified all 6 Apple signing secrets are present in GitHub. Only one macOS-only test typo (`E0061` at `src/rune_hud/tests.rs:1258`: `place_on(&studio_display(), Tuning::default())` passing 2 args to a 1-arg helper) prevented the signed macOS + Linux desktop release from publishing. Meanwhile, `misty-step/cantrip` also needs its canonical root `SKILL.md` for Spellbook `v0.7.4` and an honest auto-update audit across `Mirrodin` (Linux), `Serenity` (macOS), and `iPhone` (TestFlight).

## Outcomes
1. **Fix Mac-only Test & Publish Signed Desktop Release:**
   - Remove the stale second argument `Tuning::default()` from `place_on(&studio_display())` in `src/rune_hud/tests.rs:1258` (preserving both placement assertions and all indicator behavior).
   - Run the guarded release workflow from a fresh patch tag/version on `master` (do not move `v3.12.0` or republish intermediate packages). Verify macOS + Linux builds, signatures, checksums, and promoted download links cleanly.
2. **Auto-Update Status Across Devices (`Mirrodin`, `Serenity`, `iPhone`):**
   - Audit Cantrip's real update path for Linux (`Mirrodin`), macOS (`Serenity`), and iOS/TestFlight (`iPhone` via `.github/workflows/cantrip-testflight.yml`). Note clearly in the summary what already updates automatically vs any exact gap to close next (do not invent or fake updaters).
3. **Canonical Root `SKILL.md`:**
   - Add a concise `SKILL.md` at repo root grounded strictly in `misty-step/cantrip` `master`: architecture (Rust desktop app, `site/`, iOS), long-take recovery boundary (noting the paired eval from `f123dfc5` kept recoverable sections), release workflow & signing boundary, Light/Dark OS-default theme rule, and exact test/verify commands. Zero duplicate Spellbook prose.

## Constraints
- Never bypass signing or alter indicator behavior/tests beyond the 1-line E0061 fix.
- Never leak secrets. Keep `cantrip.mistystep.io` site intact.

## Acceptance Criteria
- Automated tests & Clippy pass on Linux AND macOS release workflow gates.
- Signed macOS + Linux release assets verified (checksums + signatures) and download links updated, OR exact external failure surfaced honestly.
- `SKILL.md` verified accurate against `master` by independent blind review.
- Auto-update status summary for `Mirrodin`, `Serenity`, and `iPhone` included clearly in the run report.
