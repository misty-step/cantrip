# Cantrip OpenRouter Evaluation & Post-Processing Bakeoff (2026-12-10)

## Experiment A: Post-Processing Bakeoff (`postproc-behavior` + `vocab-behavior` + `elevate-behavior`)

| Model | Effort | Clean Exact | Clean Relaxed | Elevate | Safety | p50 ms | p95 ms | Est $/1k |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `google/gemini-4-hydrogen` | `low` | 44/51 | 46/51 | 5/8 | 57/59 | 1898 | 3087 | $1.3848 |
| `google/gemini-3.8-flash` | `none` | 39/51 | 43/51 | 7/8 | 59/59 | 1658 | 4618 | $0.3644 |
| `openai/gpt-5.6-luna` | `minimal` | 39/51 | 45/51 | 5/8 | 59/59 | 806 | 2228 | $0.0890 |
| `qwen/qwen3.8-flash` | `none` | 35/51 | 45/51 | 7/8 | 59/59 | 1263 | 5765 | $0.0440 |
| `openai/gpt-4.1-nano` | `default` | 34/51 | 37/51 | 5/8 | 59/59 | 923 | 1355 | $0.0365 |
| `anthropic/claude-haiku-5.5` | `default` | 31/51 | 44/51 | 6/8 | 59/59 | 662 | 1183 | $0.0654 |
| `google/gemini-3.5-flash-lite` | `none` | 27/51 | 44/51 | 7/8 | 59/59 | 761 | 962 | $0.1243 |

## Experiment B: Cloud Audio Transcription (`samples/eval/manifest.json`, 5 clips)

| Model | Mean WER | Mean CER | p50 ms | Eval Cost |
|---|---:|---:|---:|---:|
| `google/gemini-3.5-flash-lite` | 10.68% | 4.39% | 1322 | $0.00083 |
| `google/gemini-3.8-flash` | 1.17% | 0.22% | 2049 | $0.00164 |
| `google/gemini-4-hydrogen` | 1.17% | 0.22% | 2353 | $0.01036 |
| `openai/gpt-audio-mini` | 11.31% | 5.97% | 1286 | $0.00081 |
| `gemini-transcribe-1` (direct) | skipped: GEMINI_API_KEY unset | - | - | - |
