---
surface: cli:cantrip
covers: [DESIGN.md, specs/cantrip_tape.qnt, crates/core/src/settings.rs, crates/app/src/ui/settings.rs]
checks:
  - npx --yes @informalsystems/quint run --max-samples=10000 --invariant=inv_safety specs/cantrip_tape.qnt
---
# Nuclear-reactor defaults

## Journey

Press the shortcut on a fresh install. If no engine is ready, Engine & Models opens. Configure and test an engine, then start a take. Speak, stop, and open the take list.
The WAV is already there. A long first take gets the same chunking, alarms,
quality checks and recovery as the hundredth.

## Contracts

- Tape persistence, a minimum 30-day retention window, the 1.5-second dead-mic
  alarm, chunking, mangle detection and cloud fallback apply to every dictation.
- Settings contains no safety switches. No environment variable or hidden
  opt-in enables these guarantees. `labs.keep_recordings` does not exist.
- With zero armed engines, starting dictation opens Engine & Models before audio capture. If all armed engines fail after capture, Recent Takes retains the WAV for Re-Transcribe.
