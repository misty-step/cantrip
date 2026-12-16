# Which shortcut gets the job done in one take?

One recording, one commit, four fresh agents. We judge the work by asking **would you accept it without another prompt or a manual fix?** A second reviewer gets the goal and the anonymous results. They can accept any number of answers, including none.

| Mode | Agent input | What we learn |
| --- | --- | --- |
| Audio | Native WAV attachment | How well the agent uses the original recording |
| Raw | One recognition result | How much a separate speech model helps |
| Clean | A light edit of Raw | Whether removing verbal clutter helps |
| Elevate | An independent rewrite of Raw | Whether restructuring preserves intent |

[First pilot results](../results/2026-12-16-voice-to-code.md) · Eight patches reviewed across two tasks.

## Rehearse without credentials

From a full clone with Git, Bash 5, Python 3.12+ and Node 22.2+, run the same [controls as CI](../../.github/workflows/voice-to-code.yml). They need no microphone, credentials or inference.

```sh
python3 -m unittest discover -s eval/voice-to-code
python3 eval/voice-to-code/poster.py --calibrate
python3 eval/voice-to-code/cases/grade.py turn-taking --calibrate
python3 eval/voice-to-code/cases/grade.py subjects --calibrate
```

The first case catches a subtle failure. On the starting commit the recording poster and the screenshot it should track happen to be identical. A one-time image refresh looks perfect. The grader changes the screenshot twice, removes the duplicate and rebuilds. The original and the superficial fix must fail. The shipped build must pass.

## Run one live trial on macOS

Use a **trusted, public project** and a synthetic brief first. The live path sends the recording to the selected Codex model. Cantrip also uses the configured speech and editing providers, subject to its own permissions. This requires an audio-capable Codex app-server, file-backed Codex sign-in, Command Line Tools, ripgrep, Node, Python, Bash 5 and GNU coreutils. Put the audio-capable client and standalone ripgrep ahead of older copies on PATH. Use a current Cantrip build with `cloud postproc --json`.

| Case | Starting revision | Synthetic brief | Grader |
| --- | --- | --- | --- |
| Poster | `990cad1d` | [Refresh the recording image](poster.txt) | `poster.py` |
| Turn-taking | `7c4c7cab` | [A short interruption](cases/turn-taking.txt) | `cases/grade.py turn-taking` |
| Commit subjects | `3d2cd516` | [Correct an abandoned idea](cases/subjects.txt) | `cases/grade.py subjects` |

Choose an unused run ID. The example synthesizes speech directly to a file. Set `VOICE_MODEL` to the selected audio-capable Codex model ID. The command spends model quota.

```sh
set -e
umask 077
: "${VOICE_MODEL:?Set VOICE_MODEL first}"
run="poster-$(date +%Y%m%d-%H%M%S)"
bench=eval/voice-to-code
private="$HOME/.local/share/cantrip-evals/$run"
python3 "$bench/stage.py" . 990cad1d "$run"
say -v Samantha -o "$private/input.wav" --file-format=WAVE --data-format=LEI16@16000 -f "$bench/poster.txt"
python3 "$bench/run.py" "$run" "$private/input.wav" --model "$VOICE_MODEL" --effort medium --seconds 600
```

- **Staging** creates four detached worktrees at `~/.codex/worktrees/<run>-{a,b,c,d}/cantrip`. Each has a separate shallow Git store with one revision and no remote. Assignment, launch order and review order are independently shuffled. For another trusted repository pass its path to `stage.py` and its directory name to `run.py --repo`.
- **Preflight** checks the file, model capabilities and two equal-length audio clips with different tone counts. It stops before uploading the task if the agent cannot distinguish them. This tests short-clip transport. Check duration limits separately for long takes.
- **Execution** transcribes once and sends identical text to the two editors. Each solver has one timed turn in a fresh session with command access to its own slot, no command network, and no plugins or operator tools. The runner limits each stage separately. A timeout, empty output or missing response stays in the results. The runner never pushes, deploys or modifies the source checkout.
- **Privacy** keeps the dispatch key, recording, generated texts, versions, timings and token counts under the private run directory. Share only the blank review sheet and anonymous artifacts. Do not commit trial files or print dictation, model responses or credentials into logs. Keep personal archives and real work out of unattended runs.

This is a CLI replay. Desktop context, paste behavior and [per-app transformations](../../src/dictation/processor.rs) require a separate shortcut test. The versioned edit receipt includes text, model use, basic sections and a short fallback description. A successful exit can still mean the model was skipped. Use the delivered result under its assigned shortcut and inspect the route after judging.

## Review before revealing

Freeze required behaviors, final decisions, exclusions and shared screenshots before generating outputs. Give the reviewer only evidence available from the original request and project. For UI, compare the running results in the same conditions. Judge a request for a diagnosis on the diagnosis. The included runner and graders target changes to files.

1. Inspect each anonymous checkout. Record timeouts and absent changes as failures. Commit only the proposed changes inside that disposable checkout, with hooks and signing disabled. Keep the original project untouched.
2. Run the case grader from this checkout. Candidate mode runs the build or test in a fresh macOS sandbox without sign-in. Inspect the diff as well, including removed tests and out-of-scope behavior. The [two additional cases](cases/README.md) have their own checks.
3. Give the independent reviewer a **copy** of `review.csv` outside the run folder. Enter 1 or 0 for behavior, scope and acceptance as-is. Require all three. Give failures a reason such as `lost_correction`, `scope`, `delivery` or `timeout`. Freeze all votes, then put the completed sheet back.
4. Reveal the paired results. Keep human approvals and automated or agent reviews in separate reports.

```sh
python3 "$bench/poster.py" --candidate "$HOME/.codex/worktrees/$run-a/cantrip"
# After all four reviews
python3 "$bench/score.py" "$private"
```

Pass multiple distinct run directories together for a batch. A win means the candidate passed on a task where Clean failed. Report net wins per hundred requests, individual serious losses, median elapsed time, retries, delivery failures and cost per accepted task. The time estimate adds the applicable Cantrip stages to that agent’s wall time. Token usage is available in each slot receipt. Compute money spent separately from actual provider charges. Keep a failed provider route visible even when the local backup worked.

## Cadence and decision

- **On changes and weekly**, CI calibrates the three historical cases and the runner tests without model credentials. Rotate one synthetic four-way live trial weekly on a trusted Mac. These are regression checks.
- **For a default decision**, enroll the first four eligible, explicitly approved fresh requests each week before seeing their transcripts. Include ordinary 2–5 minute takes and corrections. Keep a separate stress set for 15- and 45-minute briefs. Preserve a fixed set across projects covering precise maintenance, reversals, scope restraint, design, multi-file changes and long dictations.
- **During the twelve-task pilot**, repeat the exact Clean input on every fourth task to estimate ordinary coding variation. That makes 51 runs. Keep duplicates out of the headline score. Freeze model, effort, prompts, vocabulary, budget and shared context for the whole batch.
- **Before confirmation**, choose the sample size using pilot disagreement and budget. For example, forty fresh tasks take 160 agent runs. Compare Audio against Clean once at the planned endpoint. A proposed threshold is at least ten additional acceptances per hundred requests, a two-sided exact paired p below .05 and no unresolved serious scope failures. Otherwise keep the default. Confirm surprising Raw or Elevate wins on new work.

The four modes compare complete workflows. They cannot isolate the contribution of prosody. Keep [speech](../report.md) and [editing](../run_postproc_bakeoff.py) checks for diagnosis. See [Anthropic on evaluating outcomes](https://www.anthropic.com/research/demystifying-evals-for-ai-agents) and [OpenAI on overly specific tests and benchmark leakage](https://openai.com/index/why-we-no-longer-evaluate-swe-bench-verified/).
