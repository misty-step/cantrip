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

- Tape persistence, permanent artifact retention, the 1.5-second dead-mic
  alarm, chunking, mangle detection and cloud fallback apply to every dictation.
- Settings contains no safety switches. No environment variable or hidden
  opt-in enables these guarantees. `labs.keep_recordings` does not exist.
- On first launch Cantrip installs verified Parakeet weights in its private model directory.
  The release executable includes the archive for offline setup. The development executable
  fetches it automatically. While the model installs, Settings and the HUD show progress.
- With no armed engine, the record shortcut opens setup before capture. Local recognition
  requires zero cloud keys. Selecting a cloud service without its key shows an inline warning.
