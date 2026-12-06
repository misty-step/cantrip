---
surface: cli:cantrip
covers: [DESIGN.md, specs/cantrip_tape.qnt, crates/core/src/settings.rs, crates/app/src/ui/settings.rs]
checks:
  - npx --yes @informalsystems/quint run --max-samples=10000 --invariant=inv_safety specs/cantrip_tape.qnt
---
# Nuclear-reactor defaults

## Journey

Start the first take on a fresh install. Speak, stop, and open the take list.
The WAV is already there. A long first take gets the same chunking, alarms,
quality checks and recovery as the hundredth.

## Contracts

- Tape persistence, a minimum 30-day retention window, the 1.5-second dead-mic
  alarm, chunking, mangle detection and cloud fallback apply to every dictation.
- Settings contains no safety switches. No environment variable or hidden
  opt-in enables these guarantees. `labs.keep_recordings` does not exist.
- With no usable provider, Cantrip shows the failure and keeps the recording
  ready for Re-Transcribe. Provider availability never gates local capture.
