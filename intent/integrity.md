# Trust the editor and keep the original

Give each editor the transcript as data. Ask it to preserve meaning. Use its first complete, nonempty text response. Let the model judge repetitions, false starts, wording, format and length. Never count or compare words, literals, negations or hedges to decide whether to accept an edit.

Handle transport errors, provider errors or refusals reported by the provider, malformed responses, empty text and incomplete generation as failures. Check completion metadata where the provider supplies a completion protocol. Never guess truncation from the prose. Try the next eligible editor with the same instructions and original section. Never send a failed draft or an error to the next model. Keep failure reasons free of transcript content.

Keep original audio, recognition, completed edits and final output independently under the archive policy. Never promote historical rejected drafts to successful checkpoints. When editing fails everywhere, keep the original section after deterministic cleanup and allow retry from History.

## Verification

Use a false start with a repeated negative. Return a fluent edit with one fewer negative, normalized numbers and a shorter sentence. Verify one request, no repair or fallback, and distinct original and edited versions. Repeat in both editing modes and on device.

Return an empty response, malformed payload, provider error and a token-limit stop with plausible text. Verify fallback uses the original input and identical instructions. Confirm that a successful section is reusable, failed sections remain retryable and no transcript enters logs.
