# Detect changes to meaning

Treat recognition as speaker data and model output as a candidate. Preserve numeric values and multiplicity, versions, units, path spelling, identifiers, conditions, quoted strings, uncertainty, negation, point of view and ordering. Preserve existing code without introducing a surrounding explanation. Clean should stay close to the speaker's length. Elevate can be shorter, but every decision, constraint and open question must survive.

Reject an empty, refused, truncated, fenced, prefaced, implausibly expanded or substantially incomplete answer. Check completion status as well as content. Use the next eligible model or the known-good input. Preserve the reason without leaking speech into logs. Allow the speaker to inspect and recover the original.

Distinguish punctuation in model names from a negative sign. Allow equivalent spoken counts with matching context while protecting true signs, order and repetitions. A rejected edit is evidence about that section, not a provider outage. Continue later sections. With archiving on, retain rejected drafts privately and label them separately. Never deliver one, load one as a successful checkpoint or write the text into a diagnostic.

When the first model changes a protected detail, give the configured backup the original section and a conservative editing instruction specific to the failed check. Keep rejected text and provider errors out of the backup request. Validate the second result just as strictly. A transport failure alone should leave the requested editing style intact.

If a local generative editor returns a draft that fails validation, allow one punctuation and capitalization pass from the original within the same section budget. Keep the protected detail explicit. A paraphrase such as “refrain from deleting” can mean “do not delete” but a literal retry avoids guessing. Do not repeat a missing runtime or an incomplete generation. Keep the safest available result if the second answer still fails.

## Verification

Accept “Gemini Transcribe one and GPT 6.1 Terra” rendered as “Gemini Transcribe 1 and GPT-6.1 Terra”. Reject a changed version, a flipped temperature sign and an invented count. Reject all edits for the first three sections of a long take. Confirm later sections still get edited and retry cannot reuse an unsafe draft.

Remove “never” from a single sentence in an otherwise complete multi-paragraph edit. Confirm that the backup receives an instruction to preserve every negative expression. Return a second unsafe edit. Show that the original wording survived and that the user can retry from History without another recognition request.

Dictate “Do not deploy v2.4.1 to 12 nodes. Maybe test /tmp/plan_A on 12 nodes first.” Inject outputs that say deploy, change 12 to 120, remove the second count, change the path, turn maybe into certainty, or stop mid-sentence. Include a plausible-length answer with a token-limit stop. Reject every corrupted candidate while accepting punctuation-only edits.
