# Find, compare and retry a take

History opens on recent work with time, type, destination, duration and outcome. Search original and delivered text. Distinguish an empty collection from a search miss, disabled History, a loading index and a corrupt index. Preserve the selected entry during refresh. Keep long text readable, selectable and copyable through the last character.

For each take offer playback, original recognition, the edited result, actual speech and edit models, timings, fallback reasons, copy, and the relevant retry. Retry cleanup sends the saved text alone to the chosen editor after an explicit action. Re-transcription uses the original recording and requested model and language. Show work in progress and let the user compare, copy, replace and restore versions. Preserve the old text if the new request fails, the response is incomplete or saving fails. Never overwrite the raw recognition with an edit.

Keep the navigable recent index independent of durable storage. Provide direct access to archived and interrupted takes even after rebuilding or clearing the index. Deleting a take from History also deletes its original and its account copy, once the person confirms that this can’t be undone. Clearing History keeps originals. Before deletion state exactly which copies remain. Recover malformed data without overwriting the original.

## Verification

Start with an empty profile, add a 45-minute transcript and a failed take, restart and search for the last word. Retry editing and assert zero audio requests. Compare, replace, restore and reopen. Retry recognition with another model. Rotate beyond the recent index, clear it and verify the independent archive. Exercise an offline retry and a read-only disk.
