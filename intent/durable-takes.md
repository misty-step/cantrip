# The speaker keeps every take

Retain each intentional dictation indefinitely by default. Assign a distinct identity before inference. Checkpoint playable audio throughout capture, including the first take on a fresh install with no credentials. Preserve the unedited speech waveform at recognition quality, mono 16 kHz or better. A completed recording must be recoverable without a running process, model, network or database.

Persist the recognizer's verbatim result before editing. Preserve the cleaned result before personal transformations, the final text and subsequent attempts separately. Store enough metadata to identify each take, source, stage, model, time, recovery state and ordering. A write failure leaves earlier durable versions intact. Never mark a partial capture complete. Keep recording through a transient writer stall. Signal storage pressure and any gap immediately, with the last confirmed point and a way to save elsewhere.

No age, count, byte limit, search index rotation, application upgrade or History clear operation silently deletes the permanent archive. Make its location, space cost and independent deletion semantics clear. User-authorized deletion is final for the selected scope. Respect explicit retention opt-outs before recording.

Keep a portable folder per take under `archive/` in Cantrip's application support directory. Existing readers expect a standard `audio.wav`, a `captured` marker only after a successful write, UTF-8 `raw.txt`, `processed.txt`, `final.txt` and `processing.json`. A canceled take may have audio alone. Never expand clipboard or signature placeholders into the archive. Import existing Forever History text, prior versions and available recordings before the first rotation. A failed import suspends automatic eviction until a successful retry. Respect the independent History and recording choices.

## Verification

Start with no configuration. Terminate the process mid-sentence, after release, after recognition and during cleanup. Reopen without connectivity. Read every completed checkpoint through a standard audio reader and compare intact text versions. Repeat with a slow disk, a full disk, two overlapping jobs, over 10,000 entries, over 512 MiB of audio and an index rebuild. Verify the oldest take survives. Test explicit deletion and disabled retention separately.
