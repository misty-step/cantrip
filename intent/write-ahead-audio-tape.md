---
surface: cli:cantrip
covers: [specs/cantrip_tape.qnt, crates/core/src/staging.rs, crates/core/src/dictation.rs, crates/app/src/platform, crates/app/src/cli.rs, crates/app/src/ui/popover.rs]
checks:
  - npx --yes @informalsystems/quint test specs/cantrip_tape.qnt
---
# Write-ahead raw audio tape

## Journey

Start dictating and quit mid-sentence. Relaunch Cantrip, find the interrupted
take in Recent Takes by time and duration, and click **Re-Transcribe**. The CLI
offers the same operation by take ID or WAV path. Both use the original recording.

## Contracts

- Every millisecond received from the mic flushes continuously to an owner-only
  local WAV before transcription sees it. The file lives at
  `~/Library/Application Support/Cantrip/takes/<id>.wav` on macOS and
  `${XDG_DATA_HOME:-~/.local/share}/cantrip/takes/<id>.wav` on Linux.
- Stopping, cancelling, crashing or accepting a transcript preserves the tape.
  Cancelling prevents delivery, including late replies.
- The rolling retention window is at least 30 days. Only cleanly delivered
  takes can expire. Any failure, warning, cancellation, interruption or duration
  over 30 seconds protects the take from expiry until the user acknowledges it.
  The user can explicitly delete an individual take at any age.
- **Re-Transcribe Any Take** works in one click for every retained recording,
  including a previously delivered take. A retry leaves the original intact.
