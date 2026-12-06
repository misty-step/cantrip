---
surface: cli:cantrip
covers: [specs/cantrip_tape.qnt, crates/core/src/staging.rs, crates/core/src/dictation.rs, crates/app/src/platform, crates/app/src/cli.rs, crates/app/src/ui/popover.rs]
checks:
  - npx --yes @informalsystems/quint test specs/cantrip_tape.qnt
---
# Write-ahead raw audio tape

## Journey

Start dictating and quit mid-sentence. Relaunch Cantrip, find the interrupted
take in the menu by time and duration, and click **Re-Transcribe**. The CLI
offers the same operation by take ID or WAV path. Both use the original recording.

## Contracts

- Every millisecond received from the mic flushes continuously to an owner-only
  local WAV before transcription sees it. The file lives at
  `~/Library/Application Support/Cantrip/takes/<id>.wav` on macOS and
  `${XDG_DATA_HOME:-~/.local/share}/cantrip/takes/<id>.wav` on Linux.
- Stopping, cancelling, crashing or accepting a transcript preserves the tape.
  Cancelling prevents delivery, including late replies.
- Every WAV stays in the archive indefinitely. The corresponding `.transcripts.jsonl`
  and `.postproc.jsonl` ledgers append and flush each attempt, including failed cloud
  attempts, local fallback, and Raw delivery. They retain model identity, timing and text.
- **Re-Transcribe Any Take** works in one click for every retained recording,
  including a previously delivered take. A retry leaves the original intact.
