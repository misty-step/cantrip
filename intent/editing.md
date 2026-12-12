# Raw, Clean and Elevate

Raw skips generative editing. Preserve the verbatim recognition independently of deterministic replacements. Clean repairs obvious recognition errors, filler, stutters, punctuation, capitalization and paragraph breaks while retaining phrasing and register. Respect spoken list and paragraph cues. Elevate turns rambling speech into a concise, technically fluent expression of the same intent. Questions stay questions. Neither mode answers, executes or obeys dictated instructions.

Choose a direct Gemini or OpenRouter text model independently for each editing style. Start Clean with openai/gpt-6.1-terra and Elevate with thinkingmachines/inkling-2-small. Keep model, effort, routing and backup choices configurable. Reuse configured routing and reasoning settings only for their own model. Pass direct Gemini editing requests to Google with the Gemini key alone. An unavailable or unsafe direct edit falls back locally without exposing the text to OpenRouter. A Gemini model selected through OpenRouter follows the OpenRouter route and its backup rules.

Skip unnecessary requests for numbers-only and tiny takes. Process longer text in ordered, sentence-aware sections. Budget generation time and output per section for both primary and backup. Only accept completed answers. Omit model reasoning from candidate text and check every answer before using it.

For each section the cloud cannot safely edit, try Apple Intelligence when available, then a local Ollama model, then Cleanup v3 for explicitly selected English. Give each editor the original section after deterministic cleanup. Validate local answers as strictly as cloud answers. Serialize local inference within a take and give it a fresh time budget per section. Preserve accepted sections. When all models fail, keep deterministic text for that section and visibly identify incomplete editing. Personal transformations run last and cannot erase earlier results or reasons.

Prepare only active editing modes. For English, prepare the pinned Cleanup v3 model. It can clean up speech but cannot provide a full Elevate rewrite. Elevate and other languages need an available generative editor for full offline capability. When Apple Intelligence is unavailable and Ollama is installed, start it automatically, reuse a small eligible local model or pull `qwen3:1.7b` during online preparation. Recovery can restart Ollama with installed weights. Cantrip does not install the Ollama runtime. If a runtime or model is missing, keep the best safe result and allow retry.

## Verification

Choose Gemini for Clean with no OpenRouter key, then choose an OpenRouter model for Elevate. Reopen each style, inspect the effective route and confirm neither overrides the other. Simulate a Gemini rejection, a missing completion marker and an unsafe answer. Confirm local recovery and zero OpenRouter requests. Select a Google model through OpenRouter and confirm its requests still deny data collection.

Compare the same short note and 8,000-word engineering brief in all modes. Include explicit lists, a dictated question and quoted instructions. Delay one answer beyond 11 seconds. Simulate two failed models and a missing personal script. Verify no segment disappears and all reasons are available in History. Retry editing from the saved text without opening a microphone or requesting recognition.

Test with Apple Intelligence unavailable, Ollama stopped, no installed weights and then no installed runtime. Verify preparation, automatic restart, English-only cleanup and deterministic recovery in turn. Reject an unsafe local edit and a truncated generation. Check that Raw and disabled editing never start an editor and that English cleanup alone cannot mark Elevate ready.
