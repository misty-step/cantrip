# Select speech recognition independently of editing

Offer Google Gemini Transcribe 1 with domain vocabulary, general Gemini models that understand spoken audio, OpenRouter audio models and local speech models. Give a dedicated transcription model its transcription options. Give a general model an instruction to transcribe, the language hint, vocabulary spellings and the original audio. Require text output and keep instruction input separate from the media. Allow language selection or detection where supported. An explicit local choice performs recognition offline. Cloud recognition requires a configured credential. Explain what leaves the device before the first request.

For each section, use the selected provider first. On unusable output, missing credentials, timeout, rate limit, rejection or outage, Gemini can try OpenRouter Audio if enabled. Either cloud route automatically falls back to local recognition. Keep successful sections in order and reuse matching checkpoints on retry. Include the actual successful models and any fallback in the result. Preserve credentials and settings across provider changes.

For cloud recognition, reuse a verified, language-compatible GGUF model. If none is installed, automatically prepare Parakeet v3 where it supports the language, otherwise Whisper Large v3 Turbo. Resume interrupted downloads and verify the pinned digest before use. Start preparation in the background and retry on demand if a model disappears. Bound the foreground wait for setup so a stalled download leaves the speaker free to record another take. If no route completes every section, retain the recording and explain how to retry.

One desktop engine owns speech inference. Reuse its compatible loaded model and let foreground dictation take priority over meeting, retry and batch work. History should explain when the active model is busy or incompatible and allow retry. A standalone CLI can run local recognition without a desktop listener.

## Check names against the audio

When dictating in Elevate on Mac with a cloud recognizer, use an installed local recognizer to listen for names while waiting for the provider. A disagreement near a saved vocabulary term is evidence for the existing editor. Keep the primary transcript intact. Never turn one disagreement into a permanent substitution rule. A real mention of either name must still be possible.

Avoid a second network request or a download for this check. Keep the second transcript in memory on this machine. Share only the relevant spelling from the existing vocabulary hints and its counterpart in the primary transcript. Skip the check if it is unavailable. Raw, audio, meetings and unrelated takes remain independent.

## Verification

Give two recognizers a synthetic phrase with one disputed product name. Inspect the editor input and the original transcript. Repeat with an actual mention of the other product, a failed local check, an ambiguous spelling, an unrelated edit section and the next recording. No evidence should leak across takes or sections.

Switch between models on the same provider and inspect the next request. Check both the model identifier and the format of the request. Change the OpenRouter model and verify it is also used when OpenRouter acts as the optional speech backup. A first speech choice alone must leave generative editing inactive.

Simulate success, empty speech, empty provider response, missing key, denied access, throttling, malformed JSON, timeout, fully offline operation and no installed model. Check the outbound request sequence, vocabulary and language. Confirm a successful alternate is named, local recognition makes no cloud recognition request, and exhausted routes leave a playable take with a retry action.

Interrupt the first download, resume it and reject corrupt weights. Fail one section of a long cloud take and verify local recovery preserves both neighboring sections. Repeat from History during active dictation and from the CLI with the network disabled. Verify a missing final section never produces a successful partial delivery.
