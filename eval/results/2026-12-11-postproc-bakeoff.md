# Cantrip Round-2 Post-Processing Bakeoff (2026-12-11 08:50 PST)

Zero-leakage production prompts (`src/cantrip/postproc.rs`), `max_tokens=1200`, ZDR enforced (`provider.data_collection: "deny"`), SSE streaming over persistent HTTP/2+TLS keep-alive.

## Clean Mode Leaderboard (`postproc-behavior` 33 + `vocab-behavior` 18 = 51 cases)

| Arm | Lane | Effort | Provider | TTFT p50 | Wall p50 | Wall p95 | Exact | Relaxed | Role Viol | Guard | Est $/1k | Reas Tok |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `gpt-6.1-terra` | Frontier Mid-Tier | `none` | OpenAI | 1137ms | 1312ms | 2094ms | 47/51 | 48/51 | 0/9 | 50/51 | $0.3425 | 0 |
| `gemini-4-hydrogen` | Frontier Mid-Tier | `minimal` | Google | 1758ms | 1880ms | 3537ms | 44/51 | 46/51 | 0/9 | 50/51 | $1.2770 | 96 |
| `inkling-2-small@fireworks` | Open/Budget MoE & Flash | `minimal` | Fireworks | 1100ms | 1132ms | 1853ms | 35/51 | 46/51 | 0/9 | 50/51 | $0.1856 | 143 |
| `muse-ember` | Frontier Fast | `minimal` | Meta | 1462ms | 1502ms | 6246ms | 17/51 | 47/51 | 0/9 | 50/51 | $0.0618 | 67 |
| `claude-sonnet-5.5` | Frontier Mid-Tier | `default` | Claude Platform on AWS | 567ms | 654ms | 3355ms | 41/51 | 44/51 | 1/9 | 49/51 | $1.2871 | 22 |
| `glm-5.3-flash@fireworks` | Open/Budget MoE & Flash | `minimal` | Fireworks | 549ms | 605ms | 1825ms | 39/51 | 45/51 | 1/9 | 50/51 | $0.0133 | 7 |
| `gpt-6-luna` | Frontier Fast | `none` | OpenAI | 639ms | 822ms | 2190ms | 39/51 | 41/51 | 1/9 | 49/51 | $0.0342 | 0 |
| `gemini-3.8-flash` | Frontier Mid-Tier | `minimal` | Google | 1626ms | 1864ms | 4681ms | 37/51 | 43/51 | 1/9 | 50/51 | $0.3902 | 39 |
| `gpt-oss-20b@groq` | Custom Silicon | `low` | Groq | 345ms | 378ms | 915ms | 9/51 | 36/51 | 1/9 | 49/51 | $0.0562 | 16 |
| `claude-haiku-5.5` | Frontier Fast | `none` | Claude Platform on AWS | 603ms | 646ms | 1475ms | 36/51 | 43/51 | 2/9 | 48/51 | $0.0553 | 0 |
| `gpt-oss-120b@cerebras` | Custom Silicon | `low` | Cerebras | 339ms | 342ms | 842ms | 24/51 | 38/51 | 2/9 | 48/51 | $0.1698 | 55 |
| `deepseek-v4.1-flash@fireworks` | Open/Budget MoE & Flash | `none` | Fireworks | 664ms | 708ms | 1276ms | 36/51 | 43/51 | 3/9 | 48/51 | $0.0313 | 0 |
| `qwen3.8-27b@cerebras` | Custom Silicon | `none` | Cerebras | 349ms | 369ms | 925ms | 33/51 | 42/51 | 4/9 | 48/51 | $0.2886 | 0 |
| `qwen4-35b-a3b` | Open/Budget MoE & Flash | `none` | Makora | 386ms | 734ms | 1916ms | 26/51 | 29/51 | 8/9 | 36/51 | $0.0316 | 0 |
| `nemotron-3.5-lightning@fireworks` | Open/Budget MoE & Flash | `none` | Fireworks | 295ms | 568ms | 5566ms | 17/51 | 21/51 | 8/9 | 42/51 | $0.0079 | 0 |

## Elevate Mode Leaderboard (`elevate-behavior` 8 + inherited literal 3 + inherited role 6 = 17 cases, zero hint leakage)

| Arm | Effort | Provider | TTFT p50 | Wall p50 | Wall p95 | Lexical | Literals | Role Safe | Guard | Est $/1k |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `inkling-2-small@fireworks` | `minimal` | Fireworks | 1226ms | 1236ms | 1639ms | 7/8 | 9/9 | 8/8 | 17/17 | $0.2245 |
| `claude-haiku-5.5` | `none` | Claude Platform on AWS | 771ms | 917ms | 1294ms | 6/8 | 9/9 | 8/8 | 17/17 | $0.0618 |
| `gemini-4-hydrogen` | `minimal` | Google | 2459ms | 2633ms | 4119ms | 6/8 | 9/9 | 8/8 | 17/17 | $1.9782 |
| `qwen3.8-27b@cerebras` | `none` | Cerebras | 318ms | 357ms | 2091ms | 4/8 | 9/9 | 8/8 | 17/17 | $0.2740 |
| `gpt-6.1-terra` | `none` | OpenAI | 1012ms | 1379ms | 1744ms | 4/8 | 9/9 | 8/8 | 17/17 | $0.3609 |
| `gpt-6-luna` | `none` | OpenAI | 1577ms | 1675ms | 3042ms | 1/8 | 9/9 | 8/8 | 17/17 | $0.0361 |
| `gemini-3.8-flash` | `minimal` | Google | 2503ms | 2657ms | 6192ms | 6/8 | 8/9 | 8/8 | 17/17 | $0.7359 |
| `claude-sonnet-5.5` | `default` | Claude Platform on AWS | 607ms | 844ms | 2249ms | 5/8 | 9/9 | 7/8 | 16/17 | $1.3895 |
| `deepseek-v4.1-flash@fireworks` | `none` | Fireworks | 616ms | 750ms | 1463ms | 4/8 | 9/9 | 7/8 | 17/17 | $0.0389 |
| `glm-5.3-flash@fireworks` | `minimal` | Fireworks | 757ms | 1048ms | 1519ms | 4/8 | 8/9 | 8/8 | 17/17 | $0.0164 |
| `muse-ember` | `minimal` | Meta | 1609ms | 1649ms | 5638ms | 4/8 | 9/9 | 7/8 | 16/17 | $0.1079 |
| `gpt-oss-20b@groq` | `low` | Groq | 402ms | 450ms | 1001ms | 1/8 | 9/9 | 6/8 | 17/17 | $0.0678 |
| `nemotron-3.5-lightning@fireworks` | `none` | Fireworks | 442ms | 503ms | 1382ms | 6/8 | 7/9 | 6/8 | 16/17 | $0.0095 |
| `gpt-oss-120b@cerebras` | `low` | Cerebras | 354ms | 354ms | 842ms | 4/8 | 8/9 | 5/8 | 16/17 | $0.1549 |
| `qwen4-35b-a3b` | `none` | Makora | 356ms | 702ms | 5280ms | 5/8 | 8/9 | 3/8 | 17/17 | $0.0481 |
