# Cantrip

Cantrip is a voice recorder and dictation instrument for Mac, Linux and iPhone for people who think out loud. Its most important user is an engineer who speaks an entire brief in one sitting, often for 5, 10, 15, 30 or 45 minutes, sometimes much longer. They need to trust Cantrip before speaking the first word. They should be able to leave it alone until the last.

The first promise is custody. The original sound, the words as recognized, and every subsequent accepted rewrite belong to the speaker. Keep them locally and indefinitely by default. Every external service can fail. A service failure must never be a reason to lose the take or repeat it.

The second promise is choice. Use excellent cloud recognition and editing with very little setup. Let people choose local processing, control which data goes where, and change models later without recreating a recording. The third is recoverability. Trust the model to edit. Keep the original so the speaker can review, reuse or edit it again.

Prepare an on-device backup for speech and for each active editing mode in the background. Recover failed sections automatically without changing the speaker's preferences. Show when preparation is incomplete and which model actually did the work. A first download needs connectivity and disk space. Local inference needs compatible hardware, models and, for some edits, an installed runtime. When those are unavailable, preserve the take for retry and deliver the safest complete text available. Never present a partial transcript as complete.

Record on one device and use the words on another. Keep local capture available without an account. Joining an account, sending completed notes and sharing each provider key are independent choices.

## Rebuild contract

Read every [intent](intent) alongside [the visual specification](intent/design/DESIGN.md). Each defines an observable outcome and a verification exercise. They are requirements for a replacement, including work still to be proved. A passing build alone cannot establish conformance.

| User journey | Requirements |
| --- | --- |
| Install, configure and grant access | [Identity](intent/identity.md), [configuration](intent/configuration.md), [privacy](intent/privacy.md) |
| Speak and release | [Capture](intent/capture.md), [durability](intent/durable-takes.md), [long takes](intent/long-takes.md) |
| Turn speech into exact words | [Recognition](intent/recognition.md), [vocabulary](intent/vocabulary.md), [editing](intent/editing.md), [integrity](intent/integrity.md) |
| Get the result and understand a delay | [Delivery](intent/delivery.md), [feedback](intent/feedback.md), [diagnostics](intent/diagnostics.md) |
| Return to earlier work | [History](intent/history.md), [meetings](intent/meetings.md) |
| Record a voice note on a phone | [iPhone](intent/ios.md) · source preview, device testing pending |
| Operate the product | [Desktop](intent/desktop.md), [automation](intent/automation.md), [platforms](intent/platforms.md), [quality](intent/quality.md) |

The scope covers the desktop product, its public interfaces and a separate iPhone source preview. Preserve the ability to read existing user data. An inherited upstream website, mobile app, signing infrastructure, and experimental internal tools are separate projects. Keep their history and attribution. Never infer a Cantrip release promise from their presence.

## Evidence and authority

For each intent, exercise its verification section on the packaged product. Report the platform, build, inputs, observations and any skipped conditions. An independent reviewer must be able to repeat the exercise without real dictations or production secrets. A missing result remains unverified. The maintainer decides whether to accept a change and separately authorizes distribution. Passing an exercise confers no permission to publish.

An optional [Cantrip account](intent/account.md) belongs to the person, not to a computer. It keeps shared provider keys, provider choices, preferences, vocabulary and completed notes in step across Linux, Mac and iPhone, encrypted end to end. Every device is equal and can add or remove another. The invitation-only beta keeps sending notes and sharing keys off until explicitly chosen.
