# Security

Report suspected Cantrip vulnerabilities privately to [Misty Step](mailto:hello@mistystep.io?subject=Cantrip%20security%20report).
Include your platform, Cantrip version and steps to reproduce using synthetic data.
Keep secrets, private transcripts, recordings, archives and full logs out of reports.

Custom command handlers and npm dependencies execute locally with the user's
normal permissions. They are supervised for lifecycle and bounded IPC, but they
are not sandboxed.
