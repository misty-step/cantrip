# Dictate an entire brief in one sitting

Support uninterrupted recordings of 5, 10, 15, 30, 45, 60 and 120 minutes on ordinary desktop hardware. Show approaching limits before a safe handoff. Continue longer work in linked parts without silently clipping the ending. A pause to think does not finish the take. Show elapsed recording time and progress during recognition and editing.

Bound each request by audio duration, encoded size and the provider's limits. Prefer quiet boundaries. Preserve order and avoid dropping or duplicating words across cuts. Allow longer segments more time and enough output space for a faithful result, including non-Latin speech. Bound concurrent work. A slow segment cannot reorder the result. Resume after a crash or outage from verified results matching the same inputs and settings. If any recognition segment is missing, mark the take incomplete and offer recovery. Never paste a partial brief as complete.

## Verification

Use uniquely numbered sentences and technical identifiers just before and after every boundary. Include continuous speech, two minutes of silence and a short final clause. Delay the first response, disconnect during a middle segment, restart and retry. Assert the complete ordered sequence exactly once, no already-verified work charged twice on identical retry, and a preserved original even when every provider fails.

Run `cantrip cloud transcribe "$TAKE/audio.wav" --resume --postproc` twice on a 45-minute synthetic archive. Verify two independently readable result sets, stable input checksums and an intact last word. With no provider available and an invalid middle checkpoint, require a nonzero exit, empty stdout and no new completed result.
