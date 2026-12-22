# Cantrip for iPhone · Internal TestFlight

Build the standalone Cantrip app and its recording controls. The keyboard experiment and the inherited Hex mobile app have separate projects. This process never submits Cantrip for public review. Use Organizer for a local upload. The protected GitHub workflow is optional.

## Before the first upload

1. Confirm the Apple Developer team owns `io.mistystep.cantrip.mobile` and `io.mistystep.cantrip.mobile.widgets`. Check both before updating a phone that used personal signing. Export important test recordings first. A different team or identifier can change access to saved notes and Keychain items.
2. Create or confirm the Cantrip iOS record in App Store Connect. Check signing, provisioning, the app icon, the privacy policy, third-party AI consent, export compliance for encrypted sync, support contact and the internal tester group. Use a disposable account for review.
3. For CI uploads only, restrict the GitHub environment `cantrip-testflight` to protected master deployments. Add the team ID as `CANTRIP_TEAM`, an authorized App Store Connect team's key ID as `ASC_KEY_ID`, issuer as `ASC_ISSUER_ID`, and the full multiline private key as `ASC_PRIVATE_KEY`. Limit signing access to that environment. Never put credentials in a project, artifact or build log.
4. Confirm the [device checks](cantrip-ios-plan.md#verify-on-an-iphone) for the candidate and run the cross-device exercise below.

## Upload from Xcode Organizer

1. Open **Window → Organizer → Archives**. Select Cantrip and check version, build, team and source revision against the verified candidate. A local archive has not been sent to Apple.
2. Use **Distribute App → TestFlight Internal Only**. Confirm the correct team, app record and bundle ID. If Xcode offers to create a record, confirm the name, primary language and SKU first. Stop on a team mismatch or an unexpected replacement. Let Xcode manage distribution signing. Follow [Apple’s distribution guide](https://developer.apple.com/documentation/xcode/distributing-your-app-for-beta-testing-and-releases).
3. After processing in App Store Connect, answer any export compliance prompts for the actual build, review notices and add the build to the [internal testing group](https://developer.apple.com/help/app-store-connect/test-a-beta-version/add-internal-testers/). Keep the installation holding the only copy of a note intact until a backup has been verified. Public App Store distribution needs a separate eligible upload.

**What to test**

Start a voice note, pause, then speak again. Check that the timer and particles follow your voice and that the first and last words play back. Lock the phone and stop from the Live Activity. Connect using the QR code from any of your devices, compare both codes and approve only if they match. Report the build number, phone model, iOS version and the step that failed. Keep recordings, codes and keys private.

## Build and inspect

Run [Cantrip internal TestFlight](../.github/workflows/cantrip-testflight.yml) on master with a new build number and **upload unchecked**. The job runs recovery checks, archives without secrets, validates the two bundle identifiers, versions, revision, platform and privacy resources, then packages the archive with its checksum. Inspect the workflow revision before enabling upload.

Run the same archive checks on a Mac with Xcode, XcodeGen and a clean checkout. Substitute an unused build number.

```sh
out="$(mktemp -d)/iphone"
.github/release/cantrip-iphone.sh archive "$out" 4
.github/release/cantrip-iphone.sh verify "$out" 4
```

For an internal upload, run the workflow on the verified master revision with **upload checked**. Only the separate upload job receives Apple credentials. It verifies the build job’s manifest digest and archive checksum before extraction. Xcode handles distribution signing and uploads the build for internal testing only. Stop on any provisioning, identity, compliance or validation error. The signing and upload path still needs its first verified run.

Check [App Store Connect](https://developer.apple.com/help/app-store-connect/manage-builds/upload-builds/) for processing errors. Install the processed build via [TestFlight](https://developer.apple.com/help/app-store-connect/test-a-beta-version/testflight-overview/) and compare the version and build in Connections. Keep the previous working build available for rollback. Do not uninstall a phone's only copy of a recording.

## Cross-device exercise

Use synthetic speech, disposable accounts and a clean Mac profile. Keep the user's notes and credentials out of every run.

- Complete a local take on both devices before pairing. Confirm no upload. Pair with QR and verify both fingerprints. Don't share provider keys.
- Enable new notes on one device. Record a take with a distinctive ending. Check that only the new note appears on the other device. Search a word from the middle. Compare the selected text and WAV byte for byte. Repeat in reverse.
- On Mac, hold Paste Last and choose the phone take. Confirm the text reaches an isolated editor. Tap Paste Last and verify the last local output. Change a revision or disconnect before committing a stale selection and verify no text is delivered.
- Record offline, lock for 45 minutes, interrupt the connection mid-transfer, then relaunch and retry. Verify the ending and a single remote recording. Check storage-full, lost access, provider failure and manual retry. Confirm every original survives.
- Repeat with VoiceOver, Reduce Motion and larger type. Inspect both appearances and a phone without Apple Intelligence. Check the lock screen for leaks.

Keep the beta private until signing, a physical upgrade, account revocation, recovery and the cross-device recording journey have independent evidence. Public distribution requires its own review and a build eligible for external testing.
