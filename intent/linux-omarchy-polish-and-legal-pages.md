# Cantrip First-Class Linux / Omarchy Polish & Site Legal Pages

## Promises

1. Cantrip starts quietly and handles dictation and CLI control under Omarchy with its own Linux identity.
2. Visitors can read Privacy and Terms at their root URLs in either appearance.

## Why
Live inspection of Cantrip `3.8.2` running on Phaedrus's Omarchy Linux workstation (`mirrodin`, Arch + Hyprland + RTX 5070 Ti) surfaced concrete Linux rough edges — alongside `404` responses on `https://cantrip.mistystep.io/privacy` and `https://cantrip.mistystep.io/terms`. While multi-device encrypted Cantrip Accounts (extending PR #325's Mac+iPhone sync to Linux via a unified Rust crypto core) will follow cleanly once PR #325 lands, we should immediately make Cantrip's Linux / Omarchy experience rock-solid on `master` with zero Apple/Xcode coupling.

## User Stories & Experience
1. **Clean Omarchy / Hyprland background & startup behavior:** When `org.freedesktop.portal.Background` is absent on Wayland compositors like Hyprland / Omarchy (currently logging `No such interface "org.freedesktop.portal.Background"` on every launch), Cantrip falls back gracefully to standard `systemd --user` / XDG autostart registration and surfaces clear, honest status in `cantrip launch-at-login` and Linux Settings.
2. **100% Cantrip identity on Linux:** Eliminate leftover upstream `"Hex instance ready"`, `"Hex stopped"`, and `"hex annotate"` strings from Linux runtime logs, CLI output, and desktop metadata (preserving upstream attribution/license where appropriate per `intent/identity.md`).
3. **Rock-solid Linux / Omarchy Wayland dictation & CLI diagnostics:** Verify Wayland/Hyprland clipboard fallback, local Vulkan/CPU transcription fallback, `cantrip status`, `cantrip cloud config`, and clear actionable error messages when cloud providers return rate-limit/spend-cap errors (`429`/`403`) so Linux users immediately know why fallback triggered.
4. **Root `/privacy` and `/terms` on `cantrip.mistystep.io`:** Serve clean, Manaburn-styled standalone `/privacy` and `/terms` pages at `https://cantrip.mistystep.io/privacy` and `https://cantrip.mistystep.io/terms` (linking cleanly alongside existing `/ios-privacy` and `/ios-support`, supporting Light & Dark OS theme) so both routes return `200` instead of `404`.

## Acceptance Criteria
- Automated Linux tests pass on Boat (`x86_64` Linux) covering background portal fallback, clean Cantrip runtime identity strings, actionable cloud fallback diagnostics, and `/privacy` + `/terms` site routes.
- Because `misty-step/cantrip` `master` requires pull requests, open a clean, verified PR against `master` (zero Xcode dependency, zero coupling to PR #325 `codex/apple-continuity`) with complete Linux & web preview proof attached.
