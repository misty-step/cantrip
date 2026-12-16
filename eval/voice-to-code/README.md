# Cantrip voice-to-code eval

**Which shortcut gets your work done in one take?** Record a real request once. Give four fresh coding agents the same starting point and a different version of that request. Count a success when you would accept the result without a correction, another prompt or a manual fix.

## First trial

Try this small historical Cantrip bug. Describe it in your own words, with as much backtracking as feels natural.

> The little video on our home page has a poster that we have to keep updating. I was going to ask you to refresh it. Actually, make every site build pick up the dark recording screenshot from the goldens automatically, even if we delete the extra copy in the site. Keep the public listening.png URL and the same inline video. Leave the design alone.

Start at `990cad1d`. The duplicate and the original screenshot happened to match that day. A visual check alone rewards doing nothing. The private grader builds the site, changes the screenshot, builds again, then removes the duplicate and tries a third input. It checks the image bytes, inline player markup and video output. Review the diff separately for unrelated changes, broken docs and weakened checks. The later release is a control for the poster behavior only. Many patches can pass.

From the Cantrip root with Python 3.12+, Git, Node 22.2+ and the two historical commits available locally:

```sh
python3 eval/voice-to-code/poster.py --calibrate
python3 eval/voice-to-code/stage.py . 990cad1d cantrip-poster-02
```

The first command should reject the old behavior and a one-time image refresh, then accept the shipped behavior. The second prepares a **new** run. Use a fresh ID per run. Any local repository and committed revision work with `stage.py`. The pilot grader applies only to this task.

- Four clean, detached worktrees appear under `~/.codex/worktrees/<run>-{a,b,c,d}/<repo>`. Each has its own shallow Git store and no remote. Keep the store alongside the worktree. Never give a solver the live checkout.
- The dispatcher alone sees `~/.local/share/cantrip-evals/<run>/dispatch.json`. Follow its randomized mode assignment and launch order. Give the reviewer only a copy of `review.csv` and anonymized artifacts.
- These scripts handle staging, one behavioral check and scoring. They do not record, submit prompts, start agents, enforce a sandbox, schedule jobs or deploy anything.

## One take, four inputs

| Shortcut | Exactly what the agent receives |
| --- | --- |
| Audio | The original WAV as a native audio attachment |
| Raw | The saved speech recognition result |
| Clean | One Clean edit of that same recognition result |
| Elevate | One Elevate edit of that same recognition result |

1. **Freeze the task before generating outputs.** Privately record the starting commit, ordinary context, required behaviors, explicit exclusions, final decisions after corrections and what would count as a useful answer. Only grade asks inferable from the take and shared context. If a task calls for a diagnosis or a question, score that outcome. Keep advisory tasks separate from mergeable work.
2. **Generate one set of inputs.** For a controlled CLI replay, transcribe the WAV once with `cantrip cloud transcribe`, then supply the identical text over stdin to `cantrip cloud postproc --mode clean` and `--mode elevate` independently. Never edit the Clean output again to get Elevate. Freeze language, vocabulary, prompt versions, provider, model, effort and window context. Record the actual route, retry and fallback status. Exit zero can still mean basic cleanup. CLI replay lacks some [desktop transformations and context](../../src/dictation/processor.rs). Label it separately from a full shortcut test.
3. **Prove the audio path first.** Check a synthetic pair with the same words but different numbers of tones, including a cue near the end. Require correct answers from the target agent without access to tools, captions or text hints. Verify the attachment type and duration. Codex app-server's local schema exposes `localAudio`. A filename in a text prompt does not test it. A successful probe demonstrates usable audio information, without identifying the provider's internal processing. If unsupported, report the limit. Never substitute a transcript for Audio.
4. **Run fresh sessions.** Pin the same audio-capable model build, reasoning effort, tools, instructions, screenshots, CPU allocation and agent time limit. Supply just the assigned input. No shared chats, memories, writable caches or follow-up hints. Expose only one slot in each isolated worker. Deny access to sibling folders, solutions, later history, private data, publication and the network beyond approved inference. An ordinary worktree alone gives no such protection.
5. **Preserve every outcome.** Allow one agent turn with normal tool use. Set the same agent deadline per case before dispatch. For the starter task try ten minutes. Stop at the pre-agreed spend cap. Lost inputs, mode-specific timeouts and missing answers count against their assigned mode. Score a delivered fallback as delivered, flag its route and keep it in its original arm. If the evaluation machine breaks, log the invalid block and repeat all four together.

Use only opt-in material with approved providers. Keep WAVs, texts, acceptance notes and patches private, outside this repository and isolated from the other agents. Share only synthetic fixtures and aggregate results.

## Review and reveal

Have the dispatcher commit each complete answer locally in the disposable checkout. Run the trusted grader from outside the candidate in an isolated, credential-free worker. Candidate builds execute arbitrary code.

```sh
python3 eval/voice-to-code/poster.py --candidate "$CANDIDATE"
```

Give a blind reviewer the frozen goal, test evidence, anonymous diff and running result. Hide mode, prompt, session narration, timing and spend. Test required behavior and existing functionality. Accept any implementation that satisfies the request. For UI, compare matched screenshots and interactions. Judge each answer independently before ranking the close calls. Allow ties.

Enter 1 or 0 for behavior, scope and willingness to accept in `review.csv`. All three must pass. Use a short failure code such as `lost_correction`, `overreach`, `regression`, `delivery` or `timeout`. Use zeroes for a missing answer. Freeze all reviews before revealing the key.

```sh
runs="$HOME/.local/share/cantrip-evals"
python3 eval/voice-to-code/score.py "$runs/cantrip-poster-02"
```

Supply multiple run directories together for one batch. Give each distinct task one vote. Keep repeats, historical exercises and deliberately hard cases out of the fresh-task score. The script reports acceptances and **wins / losses / ties against Clean**. A win means Clean failed on the same task. Inspect every loss, particularly missed limits and invented commitments. Diagnose the first divergence in the saved inputs only after grading. Audio versus Raw covers the whole speech path. Clean and Elevate versus Raw isolate the effects of editing. None alone establishes a causal benefit from tone.

## Regular suite

An eligible task is one you would actually hand off, with a reproducible starting point, enough context to grade and permission to use every provider involved. Decide eligibility before seeing any transcript. Count unsupported upload lengths as delivery failures in the product results. Show the subset all four agents actually received separately when studying prompt quality.

| Set | Sampling rule | Purpose |
| --- | --- | --- |
| Rehearsal | The poster case above, plus an independent duplicate Clean run on selected cases | Check the grader, routing and ordinary agent variation |
| Regression | Freeze two cases from each family below across at least three projects. Run four short cases on pipeline changes and all twelve before a release | Catch regressions cheaply and inspect individual failures |
| Fresh work | Select the first four eligible distinct real requests each week before seeing outputs. Run all four modes on each | Estimate the default for actual use with 16 agent runs per week |

Start with these six families. Change projects and tasks as they become familiar.

| Family | Example of what matters |
| --- | --- |
| Precise maintenance | Preserve a URL, identifier, number, shortcut or spoken acronym |
| Mid-sentence reversal | Follow the final decision and discard the abandoned idea |
| Scope restraint | Investigate a failure without editing files or changing credentials |
| UI judgment | Preserve an existing interaction while improving a specific state, with identical screenshots |
| Multi-file feature | Cover configuration, migration, failure path and documentation when requested |
| Long design brief | Catch a quiet constraint at the start and a correction near the end of a 15 or 45+ minute take |

Include short commands and ordinary 2–5 minute rambles. Rotate at least one 15+ minute request and a 45+ minute stress case through release checks. Freeze the four artifacts when testing agent drift. Regenerate from the same audio when testing Cantrip changes. On every fourth pilot task, give an extra fresh session the exact same Clean input. This makes 51 runs for the twelve-case pilot. Keep those three duplicates out of the headline score. If two identical prompts disagree as often as two modes, increase replication before attributing individual wins to the input.

**Decision rule to try.** Treat the first twelve tasks as a pilot. Check cost, disagreement and task difficulty. Then freeze a fresh batch size and model version before scoring. For example, 40 tasks over ten weeks costs 160 agent runs. Use the pilot's frequency of split decisions to decide if a larger batch is affordable. Small differences may remain unresolved.

- Preselect Audio versus Clean as the primary comparison. Report paired net wins per 100 requests and the exact two-sided paired test on disagreements. Look once at the planned endpoint. Keep Raw and Elevate exploratory and confirm any unexpected winner on fresh tasks.
- A proposed bar for switching is at least ten extra accepted results per 100 requests, paired p below .05 and no unresolved serious safety or scope failures. Otherwise keep the existing default and report the uncertainty. Recheck surprising wins with new takes.
- Separately log end-of-speech to delivery and to accepted result, fallback rate, agent time, retries and total cost per accepted task including failures. Charge each text mode for recognition once and only its own edit. Report upload time for Audio. Never include the wait for other arms in a mode's latency.
- Look for a split by duration or request type. Test any proposed automatic routing rule on a new batch using only information available before dispatch. The best of four in hindsight is an upper bound.

Keep existing [speech](../report.md) and [editing](../run_postproc_bakeoff.py) checks for diagnosing failures. For background, see [Anthropic on evaluating agent outcomes](https://www.anthropic.com/research/demystifying-evals-for-ai-agents) and [OpenAI on overly specific tests and benchmark leakage](https://openai.com/index/why-we-no-longer-evaluate-swe-bench-verified/).
