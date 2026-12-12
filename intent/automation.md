# Operate Cantrip from the shell

Install cantrip on PATH with discoverable help, version, shell completion and machine-readable status. Keep status, settings queries, history, meeting reads, local control clients and MCP reads free of GUI launch, permission prompts and microphone access. Explicit start and restart can launch the application. Commands that produce text write only the requested output to stdout. Send diagnostics to stderr and signal failure with a nonzero exit code.

Support cloud config --init without overwriting edits, cloud transcribe FILE with provider and language overrides, optional --postproc, and cloud postproc with text or stdin and raw, clean or elevate mode. Explicit --resume on archived audio reuses verified work and writes a new version. Preserve compatibility with older command spellings and saved schema versions. Keep authenticated control and streaming services bound locally. Preserve ordered responses and cancellation. Do not let large local recordings weaken untrusted upload limits.

## Verification

Run help and all read-only queries while the app is closed and check it stays closed. Initialize twice, pipe multilingual text, supply a corrupt WAV, test a large trusted file and an oversized external request, disconnect a stream, and resume a synthetic take twice. Verify exit status, stdout parsing, schema versions, ownership and stable original files.
