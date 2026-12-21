# Keep independently recoverable edits

For a long dictation, saving time is useful only if a failed edit leaves the rest of the take usable. A whole-take cloud request was often faster, but didn't improve paragraph continuity in this sample. It lost the ability to keep successful sections when another failed. **Retain the 4,096-byte ceiling.** This is a comparison with removing it, not evidence that no other size would work.

## Paired experiment · December 2026

| Synthetic input | Bytes | Sections | Section time | Single time | Adjacent paragraph breaks kept by both |
| --- | ---: | ---: | ---: | ---: | ---: |
| Brief changing topics | 4,495 | 2 | 7.98 s | 5.74 s | 20/20 |
| Technical identifiers | 5,467 | 2 | 6.15 s | 7.09 s | 32/32 |
| Mixed speech including Arabic, Japanese, Chinese and Korean | 4,734 | 2 | 11.32 s | 5.62 s | 20/20 |
| Long inventory handoff | 62,897 | 16 | 47.33 s | 45.82 s | 450/450 |

One reference per take, with unique markers, injections of filler words and a short final clause. Both paths preserved all 658 identifiers in order, removed all 134 fillers and kept all endings. Compared with 14,114 normalized reference units, no insertions or deletions in either arm. One word was replaced with another existing word in section 12 of the handoff; one pass had no substitutions. These are structural checks, not a human rating of prose. The scorer caught planted missing and repeated paragraphs and passed the original.

Each pair used the same stock Clean prompt, input and cloud editor. One run per cell, alternating order after a seeded shuffle. The section arm used the Rust splitter, three-way ordered batching and assembly. The other made one request. Both used the same grounding check and basic fallback. No retries or local model. Wall time includes starting a fresh cloud client for each generation; this was not the production HTTP transport. The long take would request 65,457 output tokens under Cantrip's Gemini budget, near the model's 65,536 ceiling; the single response used 16,896. This did not saturate the input context or prove safety at the generation limit.

## Recovery determined the result

- **Explicit failure:** when one request failed, 15 of 16 sections could still be saved independently. One pass returned the full original without an edit. On total outage both retained every input byte; the section path stopped cloud calls after one batch.
- **False completion:** truncate the first response halfway while reporting success. The overlap check accepted the remaining prefix in both arms. Sections lost 377 normalized units, versus 5,776 in one pass including the final clause. This was an injected fault, not observed cloud behavior. Never infer provider completion from the wording of a rewrite. Check completion metadata and preserve the original.
- **Limits:** no failure on 26 live requests, only four pairs and one editor. The median paired time reduction of 15.6% doesn't outweigh the lost recovery boundary. Reconsider after demonstrating equivalent resume and failure containment on varied providers and less regular speech.

See [long takes](../intent/long-takes.md) and [editing integrity](../intent/integrity.md). The run artifacts contain the per-request metrics, fixture checksums, scoring controls and fault histories.
