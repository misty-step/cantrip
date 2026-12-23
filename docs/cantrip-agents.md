# Configure Cantrip from an agent

Open **General → More settings** to copy a setup prompt. The button only copies text. You choose the agent to run it with.

Start with the narrowest read. These commands use the speech and dictation editing settings in General. They do not launch the desktop, request microphone access, read credentials or contact providers.

```sh
cantrip cloud access --json
cantrip cloud access text --dry-run --json
```

A preview returns the proposed permissions. When the speaker has chosen the change, omit `--dry-run` and read the state back.

```sh
cantrip cloud access text --json
cantrip cloud access --json
```

| Choice | Speech recognition | Editing |
| --- | --- | --- |
| `local` | On device | On device |
| `text` | On device | Cloud allowed |
| `audio` | Cloud allowed | On device |
| `both` | Cloud allowed | Cloud allowed |

The choice is an upper bound. With no existing configuration, the first permission change keeps editing on Raw. Choose Clean or Elevate separately. A local model stays selected. Raw skips the native editor. A cloud speech model can hear everything in a recording, including both sides of a [meeting](cantrip-meetings.md). Meeting summaries have separate settings. Either cloud step can include vocabulary hints. Editing may include foreground context if the speaker separately turned that on.

The permissions apply to speech recognition and dictation editing, including retries, provider overrides and OpenCode rewrites of dictated text. They do not govern model downloads, catalog discovery, user scripts, typed-text transformations or independent integrations. `CANTRIP_OFFLINE=1` also disables automatic model downloads for that process.

A new profile starts local. Existing TOML files without the top-level `cloud_access` field keep their earlier routing. The JSON response identifies these as `legacy: true` with a permission ceiling of `both`. In a hand-edited file, place `cloud_access` above the first section header. A write preserves other choices and comments. Cantrip checks permission again before each speech or editing request, including retries during a long recording. Revoking access cannot recall requests already sent.

- `version` is 1. `access` is the saved or proposed choice. `audio_allowed` and `text_allowed` also account for `offline` in this process. Neither field claims a model or credential works.
- `changed` reports a completed write. `would_change` says whether the requested change differed from the original. `dry_run` distinguishes previews. Repeating an identical write leaves the file untouched.
- Stop on a nonzero exit. For access, model and vocabulary operations, a failed request with `--json` returns a versioned `error` object with a code and a safe message. Invalid command-line syntax still prints usage. Leave a malformed file intact and report the problem. Avoid copying configuration, keys, dictated text or vocabulary into logs.

## Give an agent your notes, vocabulary and settings

Connect an agent that runs on this computer. It needs no API key.

```sh
claude mcp add -s user cantrip -- cantrip mcp
codex mcp add cantrip -- cantrip mcp
```

| Tools | What they do |
| --- | --- |
| `find_notes`, `get_note`, `get_recording` | Search, read and fetch dictations, meetings and voice notes from this computer and every device in your [account](cantrip-account.md) |
| `list_meetings`, `search_transcripts`, `get_transcript`, `get_meeting_notes`, `get_chapters` | Work with the speakers and times of meetings recorded here |
| `list_vocabulary`, `add_vocabulary`, `remove_vocabulary` | Manage the vocabulary your devices share |
| `get_settings`, `set_setting` | Manage this computer's settings |

Vocabulary and settings need Cantrip open. Add `--read-only` after `mcp` to leave out the three tools that make changes. No tool returns a provider key, deletes a note or manages the account. The agent sends what it reads to its own model provider.

### An agent on another computer

Give it its own key. It works while Cantrip is open on this computer.

```sh
cantrip agents add my-server          # prints the key once; read-only
cantrip agents list
cantrip agents remove my-server       # the key stops working at once
```

Add `--allow-changes` for the tools that change vocabulary and settings. The service listens on `127.0.0.1:47632`. To reach it from another computer, publish it privately, for example inside your tailnet:

```sh
tailscale serve --bg --set-path /cantrip http://127.0.0.1:47632
claude mcp add -s user --transport http cantrip https://YOUR-COMPUTER.YOUR-TAILNET.ts.net/cantrip/mcp --header "Authorization: Bearer KEY"
```

Don't publish it to the open internet. A key opens every note on this computer and in the account, but can't manage the account or read provider keys. `get_recording` returns paths to download with the same key.

## Read along during a meeting

Use `cantrip meetings live` for the current provisional transcript or `cantrip meetings live --follow` to keep up with revisions. The first line of the stream is a snapshot. On each later line, keep the first `replace_from` entries and replace everything after them with `entries`. The stream stays with the original meeting. See [live meeting output](transcript-cli.md) for the file path, failure states and MCP access.

These commands read the local meeting library. They never start recording. A connected agent may send its inputs to a remote service, so check what the participants agreed to share.

## Change one model

Name the preference you need. An omitted ID reads it. Preview a new ID before saving, then verify it with a second read.

```sh
cantrip cloud model gemini-speech --json
cantrip cloud model gemini-speech gemini-transcribe-1 --dry-run --json
cantrip cloud model gemini-speech gemini-transcribe-1 --json
cantrip cloud model gemini-speech --json
```

`gemini-speech` and `openrouter-speech` change the preferred ID for one provider. The desktop speech selection and CLI default provider stay in place. A first speech preference creates a local profile with Raw output.

Read either editor with `cantrip cloud model clean --json` or `cantrip cloud model elevate --json`. To change an editor, that style must already be active. Prefix direct Google editor IDs with `gemini:`. Other editor IDs route through OpenRouter. The version 1 response returns only the requested `slot`, its `id` and the write flags above. A preview checks local settings and ID syntax. It never checks account access or model availability. Model changes preserve cloud permissions.

## Teach a spelling

Use the running desktop for vocabulary edits. The existing control API owns the list and validates entries.

```sh
cantrip vocabulary add "Cantrip" --sounds-like "can trip,kantrip" --json
cantrip vocabulary list --json
cantrip cloud vocabulary --json
```

`cantrip vocabulary remove "Cantrip" --json` removes that desktop entry and its variants. It leaves file-defined spellings intact.

`cloud vocabulary` also works with the app closed. It combines file terms first, then desktop entries, trimming whitespace and retaining the first spelling of each case-insensitive match. The version 1 response lists `terms` and `omitted` in order. Gemini Transcribe can take up to `gemini_limit` terms. Prompt-based cloud requests use at most the first `prompt_limit` entries. `config_replacements` and `desktop_entries` count separate sources. Provider hints are suggestions, and an omitted hint does not delete a stored correction.

For other preferences use `cantrip settings list --json`, `cantrip settings get KEY --json` and `cantrip settings set KEY VALUE --json` against the running app. Keep credentials in the speaker's secure store. See [desktop setup](cantrip-desktop.md) and the [CLI reference](cli.md).
