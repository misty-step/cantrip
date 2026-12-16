# Voice-to-code pilot · 16 December 2026

Two synthetic takes produced eight working patches. An independent agent reviewed the anonymous diffs and accepted all eight. Every candidate passed its behavioral checks. These cases establish that we can run the comparison. They give us no reason to change the default shortcut.

| Task | Audio | Raw | Clean | Elevate |
| --- | ---: | ---: | ---: | ---: |
| [Keep the video poster current](../voice-to-code/poster.txt) · 20 s | 25.3 s | 22.8 s | 38.9 s | 41.2 s |
| [Preserve the commit subject rules](../voice-to-code/cases/subjects.txt) · 30 s | 64.3 s | 48.6 s | 42.3 s | 53.7 s |

Each time adds the relevant Cantrip stages to one fresh agent turn, including startup. Review time is excluded. Slots ran in a randomized sequence. All used the same audio-capable coding model, medium reasoning and a ten-minute deadline. The grader saw the intended behavior and the changes. The dispatcher revealed the assignments afterward. These are agent judgments. Human acceptance and dollar cost were not measured.

## What we learned

- The poster and the golden matched on the starting revision. Doing nothing would have passed a one-build comparison. All four patches kept the poster current on later builds without the duplicate.
- The commit checker brief retracts an instruction to relax the rules. All four patches retained the rules, handled breaking changes and isolated the self-test. Clean and Raw received byte-identical text and finished six seconds apart.
- Both poster edits emitted diagnostics. That first runner only kept a flag. Follow-up probes reproduced an access denial and successful on-device editing. On the second case the new versioned receipts recorded HTTP 403 and local model completion for both edits. Neither used basic cleanup. The two trials used different Cantrip builds. Treat them as workflow checks, not a cloud model comparison.
- One installed Codex client accepted a native WAV field but the selected model could not hear the signal through it. The audio-capable client passed the two-tone-count preflight. The current check uses clips of identical length.

The [protocol](../voice-to-code/README.md) keeps these exercises separate from fresh tasks and longer speech. Future runs should track the same prompt on repeat and the worst disagreements before recommending a default.
