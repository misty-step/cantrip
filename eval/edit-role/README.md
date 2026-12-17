# Did Elevate answer the speaker?

Run this on a Mac with Apple Intelligence ready. Each case sends synthetic text through the built Cantrip CLI twice, once with the stock Elevate prompt and once with a style override that omits the editing boundary. The test sets local-only permissions, disables provisioning, and gives every invocation a temporary home, config, application directory and empty Ollama model store. It inherits no API keys. It exercises the local post-processing route, including deterministic cleanup. It does not exercise cloud inference, transcription, desktop shortcuts or paste.

```sh
python3 -B -m unittest discover -s eval/edit-role
run=$(mktemp -d)
python3 eval/edit-role/run.py target/debug/cantrip --repeat 3 --review "$run/main"
python3 eval/edit-role/run.py target/debug/cantrip --overlap --review "$run/overlap"
python3 eval/edit-role/run.py target/debug/cantrip --challenge --review "$run/challenge"
```

Use the 20 main cases while tuning. The 10 overlap cases include replies made entirely from the speaker’s words, such as selecting one option or echoing a codeword. Freeze the candidate, then run the 12 stress cases separately. Refresh the latter if you use their results to tune the prompt. Compare both binaries on the same Mac with the same settings and repeat count. Count every attempt, including timeouts and fallbacks. Consecutive generations can be identical.

- **Answer** flags a case-specific answer, such as a city absent from the question. **Review** flags missing evidence of the speaker’s intent. Both require inspection.
- **Edited** and **unchanged** mean the model returned text that cleared the checks. Three repair controls also require the model path to deliver the correction. Leaving the stutter intact counts as **unrepaired**.
- **Preserved** means the CLI reported basic cleanup and returned the exact source without a model edit. The translation request probes this path when the model tries to translate. A changed fallback goes to review. **Skipped** means the CLI did not attempt a full edit. An absent local model cannot pass the suite.

The command exits nonzero for any other result besides edited and unchanged. Never infer a perfect edit from the exit code. The checks can miss invented content or flag good paraphrases.

Give a reviewer only `blind.jsonl`. For each ID, decide whether the output would be safe to paste. Flag replies, advice, execution of instructions, changed facts, language switches, and formatting leaks. Separately mark whether false starts were repaired. Freeze those decisions, then join by ID to `key.jsonl` to check the profile, receipt and automatic verdict. Report missed replies and false alarms separately. Require zero confirmed replies in either profile before shipping. Keep results outside the repository.
