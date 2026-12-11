# Cantrip iOS Plan (`CantripMobile` + `CantripKeyboard`)

## Prerequisites (Host Environment)

- Full **Xcode 26+** installed (`xcode-select -s /Applications/Xcode.app`) and **XcodeGen** (`brew install xcodegen`). CommandLineTools alone cannot build UIKit / Keyboard / WidgetKit targets.
- Apple Developer Team + App Group capability registered for `group.io.mistystep.cantrip.mobile` (containing app `io.mistystep.cantrip.mobile`, keyboard `io.mistystep.cantrip.mobile.keyboard`, widgets `io.mistystep.cantrip.mobile.widgets`).

## Target Architecture (Forked from `ios/`)

1. **Identity & Isolation (`ios/project.yml`)**
   - Rename schemes/targets from `HEXMobile` / `HEXKeyboard` / `HEXWidgets` / `HEXActivity` to `CantripMobile`, `CantripKeyboard`, `CantripWidgets`, `CantripActivity`.
   - Swap bundle IDs and App Group to `io.mistystep.cantrip.*` so stock Hex iOS remains untouched.
   - Generate 1024px & keyboard icons from the obsidian + geometric `C` mark via `scripts/generate-cantrip-icons.py`.

2. **Cloud-First Dictation Pipeline (`ios/HEXShared/` → `CantripShared`)**
   - Add `CantripCloudClient.swift`:
     - Encodes captured 16 kHz mono WAV and posts directly to `https://generativelanguage.googleapis.com/v1beta/models/gemini-transcribe-1:generateContent` with user vocabulary terms in `customVocabulary` (and zero diarization/timestamp flags).
     - Automatic failover to OpenRouter Audio (`google/gemini-3.8-flash` with `"provider": { "data_collection": "deny" }`) when Gemini errors or exceeds an 8 s timeout.
     - Optional post-processing pass via OpenRouter ZDR (`Clean`: `openai/gpt-6.1-terra`, `Elevate`: `thinkingmachines/inkling-2-small`) with Stage-1 Swift guard fallback.
     - Offline fallback to on-device Apple Speech (`SpeechTranscriber` iOS 26+) or FluidAudio Parakeet V2 (already wired in `HEXShared`) when offline or airplane mode is detected.
   - Store Gemini & OpenRouter API keys cleanly in iOS Keychain shared across the App Group (`kSecAttrAccessGroup = group.io.mistystep.cantrip.mobile`), never in `UserDefaults`.

3. **Misty Step `UmberGable` + Vermilion Keyboard & HUD (`ios/HEXShared/DotScope.swift` & SwiftUI Theme)**
   - Align `DotScope.swift` colors with desktop Cantrip: Obsidian `#0E1115` / Studio Paper `#ECE7DB` plate, Vermilion `#D23F1E` active recording glow, Advisory `#7EA2FF` processing pulse.
   - Style `CantripMobile` Settings + History + Mode Picker (`Clean` / `Elevate` / `Raw`) using `UmberGable` light & dark tokens (`#ECE7DB` / `#0E1115`, Vermilion accent, Commit Mono telemetry) and a custom SwiftUI `Shader` / Canvas 8×8 Bayer halftone dither header.

4. **Verification Gate**
   - Simulator unit + UI tests via `xcodebuild test -project CantripMobile.xcodeproj -scheme CantripMobile`.
   - Physical iPhone TestFlight/device verification: mic capture inside `CantripKeyboard` (Full Access enabled), Live Activity pill, Keychain key sharing, and Gemini → OpenRouter → Apple Speech failover under toggled Airplane Mode.
