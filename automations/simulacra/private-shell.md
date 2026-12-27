+++
schedule = "every-2d"
device = "a terminal in a disposable offline profile"
verifies = ["automation/1", "privacy/1", "mac-test-fix-signed-release-autoupdate-and-skill-md/3"]
+++

# Ask an agent what it can hear

With the app closed, use the supplied skill to inspect readiness, find a saved transcript and preview allowing only text editing. Compare that with speech-only, both and neither. Try an explicit cloud override while offline. Opt out of retention for a new fixture.

## Observer

Match SKILL.md against help, CLI JSON, MCP reads and exit codes. Check no GUI, permissions, audio or file changes on inspection. Verify preview preserves config bytes and comments. Count simulated requests by permission and check that backups, retries, streaming and logs never leak disallowed content. Confirm the opt-out leaves prior originals intact.
