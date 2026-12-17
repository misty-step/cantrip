# Trust the editor and keep the original

Give each editor the transcript as data. Ask it to preserve meaning. Let the model judge repetitions, false starts, wording, format and length. Never enforce numeric spelling, count hedges or negations, or ask a second model to repair a stylistic change.

Keep a desktop backstop against the editor taking the other side of the conversation. Require a recognizable connection to the speaker’s words, flag a standalone question turning into a statement and decline one-word command completions. Preserve the source on rejection, show why, keep retry available and never store a rejected edit as a completed checkpoint. This deliberately favors an original over a radical paraphrase. The check cannot establish semantic fidelity. Measure direct answers, source preservation and editing quality separately.

Handle transport errors, provider errors or refusals reported by the provider, malformed responses, empty text and incomplete generation as failures. Check completion metadata where the provider supplies a completion protocol. Never guess truncation from the prose. Try the next eligible editor with the same instructions and original section. Never send a failed draft or an error to the next model. Keep failure reasons free of transcript content.

Keep original audio, recognition, completed edits and final output independently under the archive policy. Never promote historical rejected drafts to successful checkpoints. When editing fails everywhere, keep the original section after deterministic cleanup and allow retry from History.

## Verification

Use a false start with a repeated negative. Return a fluent edit with one fewer negative, normalized numbers and a shorter sentence. Verify one request, no repair or fallback, and distinct original and edited versions. Repeat in both editing modes and on device.

Return an empty response, malformed payload, provider error and a token-limit stop with plausible text. Verify fallback uses the original input and identical instructions. Confirm that a successful section is reusable, failed sections remain retryable and no transcript enters logs.

Run the [editing role evaluation](../eval/edit-role/README.md) with stock and custom instructions. Confirm no answers are delivered, including for high-overlap commands and quoted prompt injection. Report language changes, lost details, unchanged outputs and source fallbacks separately.
