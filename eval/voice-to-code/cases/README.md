# Two historical Cantrip tasks

These public regression cases supplement [the poster pilot](../README.md). Each text file is an original synthetic brief with a spoken change of mind. Record each once in your own words for a natural trial, or use a fixed synthetic reading to rehearse the pipeline. Label the source and keep the resulting audio outside Git. Only give each solver its assigned version of the take.

| Brief | Start | Shipped control | What the grader checks |
| --- | --- | --- | --- |
| [Turn-taking](turn-taking.txt) | `7c4c7cab` | `eae6bc64` | A brief noise holds a reply until speaker playback takes over. Push-to-talk clears both the hold and the hearing indicator. Existing speech, timeout and headphone interruption behavior survive. |
| [Commit subjects](subjects.txt) | `3d2cd516` | `daeb4a5b` | Offline self-tests survive inherited pull request variables. Real checks honor remote branches over local names, accept scoped and unscoped breaking changes, ignore docs and reject bad HUD and bar changes. |

Use Python 3.12+, Git 2.28+ and Bash 5 from the Cantrip root. With the four historical commits available locally, verify both graders before dispatch.

```sh
python3 eval/voice-to-code/cases/grade.py turn-taking --calibrate
python3 eval/voice-to-code/cases/grade.py subjects --calibrate
```

Expect `playback-stalled` and `self-test` on the respective base commits and `pass` on both shipped controls. The first test feeds generated PCM into the historical conversation loop with stubbed I/O. The second makes local Git commits in a temporary repository with no remote. Neither requires a microphone, playback, model, credentials or internet.

For a trial, follow the [four-way protocol](../README.md). Substitute the case's start revision in the staging command and use a fresh run ID. After the dispatcher commits an answer, run the corresponding grader in a disposable worker with no credentials, network, private files, other slots or answer key. Grading executes candidate code. A temporary export alone provides no security isolation.

```sh
python3 eval/voice-to-code/cases/grade.py turn-taking --candidate "$CANDIDATE"
python3 eval/voice-to-code/cases/grade.py subjects --candidate "$CANDIDATE"
```

Use only the line for the assigned task. Require exit zero and `pass` for the behavioral check. Review scope and usability blind, including whether the self-test still exercises genuine failures. Keep these historical controls separate from fresh work when deciding the default shortcut.
