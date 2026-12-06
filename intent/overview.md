---
surface: cli:cantrip
---
# Cantrip

Cantrip is nuclear-reactor speech-to-text for macOS and Linux. A person holds
the shortcut, speaks, and gets text in the field where they started. A meeting
produces a Markdown note with decisions, actions and a timestamped transcript.

The shortcut checks readiness before the microphone opens. With zero ready engines it opens Engine & Models. During capture the HUD sits at top center, 14 points below the usable screen edge. Recent Takes provides recovery and copying from Settings.

“If a user has a problem with your application, it is your fault — the failure
case should not be possible.” Losing captured speech is architecturally
impossible. The microphone writes to a local tape first. Every transcript,
including a second attempt days later, derives from that tape.

- [Write-ahead audio tape](write-ahead-audio-tape.md) keeps the original available.
- [Chunked long takes](chunked-long-takes.md) makes hours of speech recoverable in parts.
- [Fail-loud guards](fail-loud-guards.md) shows what the mic hears and when recognition fails.
- [Zero-config safety](zero-config-safety.md) makes those guarantees part of every take.

[DESIGN.md](../DESIGN.md) defines the visible and audible surfaces. A unit's
Proof lives under `.mirari/proofs/`. The [Quint model](../specs/cantrip_tape.qnt)
checks the tape lifecycle independently of desktop verification.
