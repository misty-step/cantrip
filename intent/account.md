# A private Cantrip account

Create an account on the Mac. Scan a five-minute code from Connections on the phone and compare the same short fingerprint on both screens before approving. No password, email, second provider subscription or Apple cloud entitlement. In the private beta one Mac owns the account and one iPhone can join it. Local users need none of this.

On iPhone, show the rear camera while scanning. Make permission refusal, unavailable preview and unrelated codes actionable. Release the camera when leaving the scanner. Accept one valid Cantrip code per attempt and never store frames or copy the secret to the clipboard.

An account starts empty. Offer each existing provider key independently. A shared key becomes usable for an explicit phone request without copying it by hand. A local phone key wins. Turning sharing off stops future retrieval. Explain how to rotate a copied key at the provider. Pairing never authorizes inference.

Each device chooses whether to share completed dictations and voice notes. Show the scope, space used, and progress or the next recovery action. Open the other device’s text and retrieve audio on demand. Never ingest shared notes as new local recordings. Deleting an original also deletes its account copy, from the device that made it. Anything else that removes a local file, such as expiry, a moved folder or a restored backup, never does. Network failure, insufficient space or loss of account access must leave the recording and local app usable.

Encrypt content, titles and provider credentials on the devices. Keep long-lived secrets in Keychain. The service can learn account and device identifiers, object sizes, timing and access patterns. It must reject uninvited accounts, reused or expired codes, mismatched approvals, unauthorized changes and writes beyond the account’s limit. A finished meeting is sent as one note, like a dictation. Never collect keyboard, configuration, diagnostic or window data. Test with disposable fixtures, including revocation and corrupt ciphertext.

Keep encrypted recordings in object storage and everything else in the account’s own database, so an account has room for every recording its devices share. The owner pays for that space. Only invited accounts may store anything. Before anyone else’s recordings are kept here, storage must become a paid feature.

## One library on Apple devices

A completed take from a paired device belongs in the normal chronological library. Search both origins together, mark the source device, and keep each version independently copyable. An incoming note is a read-only projection of its owner. Never add it to the local archive, local retention, automatic processing queue, meeting context, or the next upload. Download audio only on request. A sync failure must leave the original usable.

On Mac, holding Paste Last offers the phone's text in the existing picker. A tap still pastes the last local result. The selected version is bound to its exact contents. Reject a selection if the snapshot changes under it or authorization is lost. On denial or disconnect, drop shared text and credentials from the active client. An in-flight note remains unpublished until the complete authenticated manifest is visible. A newly finished take during a transfer must trigger another pass after it finishes.
