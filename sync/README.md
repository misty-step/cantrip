# Cantrip sync service

This Cloudflare Worker has its own deployment and storage. It serves the private Apple client beta. It is independent of the marketing site and has no public signup.

Run `node --test sync/api.test.mjs` with Node 22.13+ and `ios/Cantrip/check.sh` on a Mac. Build the Worker with `wrangler deploy --dry-run` from this directory. Production needs the existing Durable Object namespace and an approved invitation allowlist. Keep observability, workers.dev and preview URLs disabled.

## Provisioning

Generate 32 random bytes per invitation on the owner's trusted machine. Store the lowercase 64-character hex representation without a newline in the Cantrip support folder under `Account/invite` (private directory, owner-only file). Keep this file off shared storage. The SHA-256 hex digest of its UTF-8 text identifies the account. The Worker secret `ACCOUNTS` contains only approved digests separated by commas. Preserve existing approved digests when changing that secret. Never put raw invitations, bearer tokens or pairing codes in URLs, source, logs or command-line arguments.

For a live check use a fresh disposable invitation that is never used by a real client. The test creates and deletes its own account. It cannot attach to an existing owner. Remove its allowlist entry after the run and verify the change once it propagates.

```sh
xcrun swiftc -swift-version 6 -D ACCOUNT_TEST ios/Cantrip/Account/{Vault,LibrarySync,Account}.swift \
  ios/Cantrip/Tests/AccountTests.swift -o "$scratch/AccountTests"
"$scratch/AccountTests" "$scratch/disposable-invite"
```

## Boundaries

- The service authenticates a device by hashing its independently generated bearer token. Mac creation requires the corresponding invitation. A new token cannot replace a registered owner.
- A one-use QR carries an account ID and fresh random seed. HKDF separates the claim token, fingerprint and encryption keys. After scanning, both devices display a fingerprint of the requesting device token hash keyed with the QR secret. Mac approval binds the encrypted root to that exact device. The service never receives the QR seed. Phone authorization is checked on every operation. A stale peer cannot finish a write after unlink.
- AES-GCM authenticates ciphertext against the account and purpose, including provider name or origin, object and revision. Audio is chunked. HMAC object identifiers hide the contents but reveal repeated chunks within an account. Provider changes are explicit. Notes use separate namespaces per source. One writer per namespace publishes the manifest last. Transfers preflight free space and charge actual stored objects. Incomplete chunks can persist until retry or account deletion.
- This is a private beta. There is no external security assessment, rollback protection against a hostile storage operator, multi-owner merge, lost-device key recovery or remote wipe of previously downloaded data. Revoking a phone prevents further authenticated retrieval. It cannot erase keys already obtained by a compromised phone. See [user controls](../docs/cantrip-account.md).
