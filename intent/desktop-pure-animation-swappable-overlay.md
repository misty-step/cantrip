# Desktop Pure-Animation Dictation Overlay: Swappable Stipple and Pixelated Matrix

Make Cantrip's desktop dictation overlay (macOS, Linux Wayland/X11, and Windows via `src/rune_hud`) a serene, pure-animation instrument with zero clutter and two swappable visual styles—deleting legacy HUD modes and on-overlay text entirely.

## User Stories & Experience

### 1. Zero Text on the Dictation Overlay (Pure Symbolic Animation)
- **Eliminate all overlay text:** Completely delete live transcription preview (`rune_ui/live_text` / streaming words beside the HUD), word counters, and elapsed duration timers from the desktop dictation overlay. Showing streaming words signals distrust in the transcription; the overlay must communicate **listening, live voice energy, transcribing/finishing, and done** purely through animation.
- **Rare errors stay off the overlay:** If a microphone, credential, or transcription error genuinely requires user attention, surface it cleanly in a separate popover, modal, or Settings view—never as prose stamped onto the dictation overlay.

### 2. Two Swappable Overlay Styles in Settings (`Stipple` + `Matrix`) — Delete Legacy Clutter
- **Keep `Stipple` (particle style):** Preserve and polish the organic particle-based animation style as option 1.
- **Add `Matrix` (pixelated LED dot-field style):** Implement the crisp pixelated dot-matrix animation style inspired by our HUD playground's `matrix` direction as option 2, with a **clean, subtle floating container plate/backdrop** (translucent dark/light-adaptive capsule with subtle border/shadow) so it stays crisp and legible over busy tiled Hyprland/Omarchy windows as well as bright white documents.
- **Subtract legacy HUD styles:** Explicitly remove superseded legacy desktop HUD renderers (`classic`, `dot_scope`, `wisp` if distinct from `Stipple`) so Cantrip maintains exactly two intentional, crisp, GPU-accelerated overlay styles (`Stipple` and `Matrix`), selectable cleanly in Settings with a live preview.
- **Scope:** Desktop (`src/rune_hud` across macOS, Linux Wayland/X11, Windows). Defer iOS/Android mobile overlays to a separate mobile pass.
- **Verification:** Run Rust checks/tests (`cargo test` / clippy on Linux), capture visual proof of both `Stipple` and `Matrix` (including `Matrix` over dark tiled and light backgrounds in Light and Dark themes) across recording/processing states, and merge cleanly to `master`.
