# Cantrip for iPhone · review worksheet

**Draft only.** The operator reports that ASC still has 0.4.1 (6) attached. Source baseline `cb726d58e650b55f1c22b1cf7d75469fc464b46a` is operator-attributed. The local archive has a development revision marker, so it cannot independently establish that SHA. Its app reports 0.4.1 (6) and widget 0.4.1 (5). Local candidate settings are 0.4.1 (7) for both targets. Confirm build 7 is available and verify both bundle versions and revision before distribution. This is an unsigned local candidate only.

## Standalone App Review notes for the proposal

> No sign-in, Mac or API key is needed to record, play or review notes. On an iPhone, tap Record, allow microphone access, say “Move the sample meeting to Friday” and tap Stop. Open the note, tap Play, then inspect Raw. Apple Speech runs on device and may require language assets. On supported devices with Apple Intelligence enabled and ready, select Clean → Clean up or Elevate → Elevate for a local edit. Use Note options → Delete note → Delete recording and text to remove the sample.
>
> Connections → Privacy policy opens offline. On-device processing only in Connections blocks new cloud inference, independently of account sync and Files. With this switch off, optional cloud actions need the corresponding key in Connections or a key shared by a paired Mac. Cloud edits via OpenRouter lets you choose Gemini Helium (default) or GPT-6.1 Terra separately for Clean and Elevate. Choosing a model sends nothing. For audio, open Note options → Transcribe with Gemini and review the Send audio to Gemini confirmation. For text, select Clean or Elevate → Send transcript to OpenRouter. Cancel sends nothing. Send text once authorizes that edit. Use only authorized test access with synthetic content.
>
> Optional encrypted sync requires an invited Mac owner. On the owner Mac, open General → Account → Pair iPhone. On iPhone open Connections → Cantrip account → Scan Mac code, allow the camera, then scan within five minutes. Compare the codes and confirm Codes match. Pair iPhone on the Mac. The Mac chooses which keys to share. Each device separately chooses whether to send notes.

**Before pasting** supply the approved access plan below. Build 6 lacks the policy screen and sends immediately on the named OpenRouter button. Do not use these proposal instructions for it. Leaving “Sign-in required” unchecked describes local use only.

Simulator references for the proposal · [Privacy policy](../ios/Cantrip/Tests/Goldens/privacy.png) · [Clean](../ios/Cantrip/Tests/Goldens/clean-permission.png) · [Elevate](../ios/Cantrip/Tests/Goldens/elevate-permission.png)

## Access and deletion

[Apple's checklist and §2.1](https://developer.apple.com/app-store/review/guidelines/#app-completeness) require review access to account features and any necessary resources. No reviewer access is provisioned here. A static QR expires. Choose an isolated, pre-enrolled review Mac/account with reproducible access to generate a fresh code, or defer pairing in an approved public variant. If security or legal constraints prevent providing an account, seek Apple approval for a fully featured demo. Provide a permitted way to review optional provider actions too. Never assume reviewers have personal keys or can spend money. The simulator stub is for tests only.

| Action | Effect in this source |
|---|---|
| Mac General → Account → Create Cantrip account | Requires a private invitation file. The Mac derives the account ID from it, persists an owner login and sends `create`. The Worker requires an allowlisted account ID. A pending Mac creation can retry. |
| iPhone Scan Mac code | Sends `join` for an existing owner, then waits for Mac `approve`. Stores a non-owner login. No automatic phone signup, signup button or external registration link. |
| Disconnect iPhone on either device | `unlink` removes pending pairing, phone access, envelope, both shared keys and upload reservations. Owner and shared notes remain. The Mac retains owner access. |
| Forget on this phone | Clears local account access without calling the server. It does not revoke the phone remotely or free the pairing slot. |
| Linked owner Mac → General → Account → Delete account → confirm | `destroy` rejects a phone and clears the active vault for the owner, including notes, credentials and authorization. Local access is then cleared. The separate invitation and server allowlist can survive. No remote erasure of independent copies, Files exports or provider data. |

Evidence in [account UI](../ios/Cantrip/Account/AccountView.swift), [client](../ios/Cantrip/Account/Account.swift), [local storage](../ios/Cantrip/Account/Vault.swift), [Worker](../sync/worker.mjs) and [vault](../sync/api.mjs). [Apple §5.1.1(v) guidance](https://developer.apple.com/support/offering-account-deletion-in-your-app/) includes automatic accounts and external creation links. It does not expressly decide this pairing-only case. Lowest change is to disclose the Mac path and flag it for review. Lower review risk is an iPhone initiation flow with owner confirmation and a completion path if the Mac is unavailable. Neither unlink nor forget constitutes deletion. Pairing remains available. No account behavior changed.

## ASC App Privacy proposal

Answer **Yes** to collection for the version with pairing and optional providers. All rows below use **Linked to user = Yes**, **Tracking = No**, **App Functionality = Yes**. No tracking domains or advertising purposes. Apply the additional purpose only as indicated.

| ASC type | Basis | Additional purpose |
|---|---|---|
| Audio Data | Encrypted synced voice notes, optional Gemini audio | Other Purposes* |
| Other User Content | Titles, transcripts, edits and model instructions with user content | Other Purposes* |
| User ID | Pseudonymous sync account ID | — |
| Device ID | Device-specific credential hashes identify enrolled clients, no hardware ID | — |
| Product Interaction | Pairing, sharing and provider use, storage state | Other Purposes* |
| Other Data Types | Encrypted provider secrets retained for sharing | — |

[Apple defines collection and linkage](https://developer.apple.com/app-store/app-privacy-details/) by off-device retention beyond a real-time request and ability to associate records with an account or device. These are recurring features. Encryption protects content but account association remains. The last three rows expand the operator's incomplete ASC selections. Device ID and Other Data Types conservatively classify app-issued credentials. No evidence here of ad tracking, contact-list access, location collection or transfer of scanner images. On-device-only processing is excluded.

\* The [manifest](../ios/Cantrip/App/PrivacyInfo.xcprivacy) conservatively includes potential product improvement on unpaid Gemini inputs, outputs and usage. This is a disclosure judgment about direct user-key services, not evidence of Misty Step training models. Confirm applicable partner treatment, provider and infrastructure retention, IP use and any analytics before finalizing. If the release restricts eligibility or changes sync, reconcile both disclosures again. The manifest does not publish an ASC label. CA92.1 describes app-only UserDefaults access for the two model choices and on-device switch. It adds no collected data type.

Prepare the support URL `https://cantrip.mistystep.io/ios-support/` alongside the policy. Verify support inbox coverage before publishing. Use [the offline policy](../ios/Cantrip/App/iPhonePrivacy.txt) as the single source. Run `node site/scripts/ios-privacy.mjs target/review/ios-privacy` from the repository root. Verify the contact inbox, effective date and retention statements, then have the operator host both files and check unrestricted HTTPS access to the page and CSS before entering a URL in ASC. The proposed path is `https://cantrip.mistystep.io/ios-privacy/`. No public URL verified. [Apple §§5.1.1 and 5.1.2](https://developer.apple.com/app-store/review/guidelines/#privacy) cover policy access and explicit permission for third-party AI. A per-edit alert is our proposed way to obtain permission.

## Processing and remaining checks

- Apple Speech is local by default. Apple Intelligence edits depend on availability. A local failure does not authorize cloud use. Sync and Files are independent opt-ins.
- [Provider requests](../ios/Cantrip/App/Provider.swift) use Gemini `gemini-transcribe-1:generateContent` for confirmed WAV transcription and OpenRouter `/api/v1/chat/completions` for text. Both cloud modes default to [Gemini Helium](https://openrouter.ai/google/gemini-helium/) (`google/gemini-helium`). Users can choose `openai/gpt-6.1-terra` independently per mode. Both require OpenRouter. Helium uses its native reasoning default. Terra retains the existing Clean effort and uses minimal for Elevate. The direct Gemini key remains audio-only. No model fallback list is sent. On-device titles remain local. [Routing](https://openrouter.ai/docs/guides/routing/provider-selection) requests `data_collection: deny` without host pinning or a zero-retention guarantee. Existing local retries remain unchanged.
- [Google terms](https://ai.google.dev/gemini-api/terms) specify 18+, restrictions on likely under-18 access, professional/business use, supported regions and paid services for clients available to users in the EEA, Switzerland or UK. [OpenRouter terms](https://openrouter.ai/terms) specify 18+ and applicable model restrictions. Confirm the intended audience and permitted provider use before release. Neither a personal API key nor the ASC age override verifies eligibility. No eligibility gate has been added.
- US-only availability per operator. [Apple's DSA guidance](https://developer.apple.com/help/app-store-connect/manage-compliance-information/manage-european-union-digital-services-act-trader-requirements/) addresses EU distribution. ASC can still ask for a status response on submission. No demonstrated US submission block from that flag. No account-wide declaration is proposed.
