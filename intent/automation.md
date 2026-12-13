# Operate Cantrip from the shell

Install cantrip on PATH with discoverable help, version, shell completion and machine-readable status. Keep status, settings queries, history, meeting reads, local control clients and MCP reads free of GUI launch, permission prompts and microphone access. Explicit start and restart can launch the application. Commands that produce text write only the requested output to stdout. Send diagnostics to stderr and signal failure with a nonzero exit code.

Support cloud config --init without overwriting edits, cloud transcribe FILE with provider and language overrides, optional --postproc, and cloud postproc with text or stdin and raw, clean or elevate mode. Explicit --resume on archived audio reuses verified work and writes a new version. Preserve compatibility with older command spellings and saved schema versions. Keep authenticated control and streaming services bound locally. Preserve ordered responses and cancellation. Do not let large local recordings weaken untrusted upload limits.

Let a person or agent inspect, preview and set the same cloud permissions as the desktop for speech recognition (including meetings) and dictation editing in a single command. Distinguish local, text editing only, audio recognition only and both. A permission allows a step without forcing its provider. Keep an existing profile's routing unless explicitly changed. A provider override, retry, shortcut or fallback must never expand permission. Changing permissions preserves model choices, retention, custom fields and comments. A preview must not write, access credentials, launch the app or contact a provider.

Expose the actual merged vocabulary and any omitted terms as structured data. A caller can distinguish a provider hint from a saved correction, add a canonical spelling and its mishearings through the existing vocabulary commands and verify the result without rewriting a settings file.

Allow an agent to inspect, preview and change one provider's preferred speech model or the active editor's model without changing permissions, the selected provider, the editing style or the other preferences. Require the caller to name the preference. Keep these operations independent of credentials, catalog requests and saved speech.

## Verification

Run help and all read-only queries while the app is closed and check it stays closed. Initialize twice, pipe multilingual text, supply a corrupt WAV, test a large trusted file and an oversized external request, disconnect a stream, and resume a synthetic take twice. Verify exit status, stdout parsing, schema versions, ownership and stable original files.

Exercise all four combinations with existing profiles and a new folder. Verify that a blocked step uses local inference even with an explicit provider override. Reapply without rewriting, reject unreadable configuration untouched and confirm a dry run leaves the original bytes intact. Merge duplicate spellings across both vocabulary sources and inspect the provider cap.
