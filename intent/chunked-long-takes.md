---
surface: cli:cantrip
covers: [specs/cantrip_tape.qnt, crates/core/src/dictation.rs, crates/core/src/staging.rs, crates/app/src/net.rs]
checks:
  - npx --yes @informalsystems/quint test --match=longTake specs/cantrip_tape.qnt
---
# Chunked long takes

## Journey

Speak for 35 minutes or two hours. Watch the completed chunk count advance.
After an interruption, reopen the take and resume at the first unfinished
chunk. Read one transcript in speaking order.

## Contracts

- Recognition consumes overlapping 2–5 minute windows from the durable tape.
  The final tail may be shorter. Every request fits its provider's payload limit
  independently of the total recording length. Parakeet divides each window into
  segments of at most 30 seconds before running the ONNX encoder.
- Each completed chunk's bounds, accepted text and progress survive restart.
  A failure in a later chunk leaves earlier results available for partial recovery.
- Stitching emits the shared boundary once, preserving intentional repetitions
  outside the overlap. Completion requires accepted text for every speech chunk.
