# Turn a meeting into reviewable notes

Meetings is a separate, opt-in workspace in every build, including developer builds. Show setup and needed permissions before capturing. Clearly signal when meeting recording is active, which microphone and system audio sources are in use, pause and stop. Detecting a call must never silently authorize recording it. Permit manual start, file import, review and Markdown export. Personal dictation remains usable during a meeting and gets priority for shared resources.

Offer to record a detected call by default after opt-in. Let the user decline just this call or remember a preference for one service. Automatic recording requires a deliberate choice and a visible indication. Turning Meetings off ends an active capture through the normal stop path, keeps the recording and stops checking for calls. Keep recognized call titles and addresses out of diagnostics.

Use the selected speech model and the same audio permission as dictation. Disclose when cloud speech providers can receive microphone and call audio before the user enables Meetings and while they review or configure recordings. A local-only or text-only choice must keep meeting audio on the device.

Treat a completed recognition with no words as a normal part of a call when there is no evidence of lost speech. Avoid sending background noise to speech providers. Check ambiguous results locally, preserve quiet voices and keep real recognition errors eligible for recovery. A quiet interval must not cause an entire track to be transcribed again. Keep recoverable gaps visible in Meetings. Automatic meeting recovery must never display personal dictation notices or replace its last result.

Keep both speakers when their words overlap. A loud local reply and a quiet remote voice can have the same rhythm. Without independent evidence of echo, similar timing alone must not erase the reply.

During a recording, let a local agent read the same provisional transcript as Meetings via the CLI or MCP. Allow the CLI to follow changes through final transcription. Use the one private file in the recording folder, subject to meeting retention. No extra export, server, inference or account is needed. Attach only to an actual recording. Never silently substitute a past call, an import or the next call. Distinguish waiting for speech, interrupted transcription and a published transcript. Corrections replace earlier words and speaker labels.

An empty transcript never authorizes deletion. Keep the recording and its export under the chosen retention settings, even when a final pass finds no speech during import or recovery. Report the empty transcript in Meetings, offer direct access to any saved audio and omit generated notes. Reserve discard events for an explicit discard.

With Summaries enabled, give an unnamed meeting a short, specific title from its transcript as soon as it finishes. Prefer the subject or decision over a date, greeting, service name or meeting code. The chosen writer can refine the name using the whole discussion. Keep a local title if that writer fails or is unavailable, without sending the transcript to another service or holding up publication. Respect Summaries off, user renames, meaningful call and calendar names and named imports. Keep titles consistent in Meetings, search and exported Markdown.

Keep timestamped segments in speaking order. Distinguish available speakers without inventing identities. Link chapters, decisions and action items back to what was said. Show incomplete processing explicitly and allow resumption from retained source material. Preserve exports on expiry or removal of an internal copy. Meeting retention and export settings are separate from the dictation archive. Explicit deletion moves the meeting folder to the system Trash. Include tracked exports only when the user chooses to trash those too.

Keep a visible recording signal distinct from dictation, with an elapsed clock that stays aligned as seconds change. Respect the choice to hide the menu bar timer. Let the speaker find the recording controls without disturbing the call. Use the same visual language for the offer, recording, review and recovery.

## Verification

Follow an active synthetic meeting alongside a newer import. Check silence, a partial line, a speaker correction, a replaced file and a final pass. End the recording unexpectedly and confirm a stale lock never selects that transcript. Verify the reader creates no files.

Use prerecorded two-speaker and silent tracks, no live call. Test permission denial, missing system audio, dictation during capture, interrupted import, duplicate names and a meeting with no decisions. Open a timestamp from a note, search the transcript and compare a Markdown export after deleting the internal copy.

Complete a recording with audio and zero recognized words. Verify that the exported file, playable audio and empty transcript survive and that subscribers receive one finished event. Confirm that a failed or interrupted pass never announces completion.

Finish a synthetic call that opens with small talk and reaches a concrete decision. Check the topic in the meeting list and Markdown with the chosen writer available, unavailable and turned off. Rename during recording, reprocess the transcript and restore it. No generated title may displace the user's name or expose a deleted line.
