# Cantrip sync service

The private beta uses one SQLite Durable Object per account, separate from the marketing site. Production requires the existing namespace and the approved invitation allowlist. Keep observability, workers.dev and preview URLs disabled.

## Local verification

From this directory with Node 22.13+:

- `node --test api.test.mjs` checks both protocols, migration and HTTP dispatch with disposable SQLite storage.
- `npm ci && npm test` also runs Tear against the real handler with 100 generated peer histories. Replay a reported failure with `node tear.mjs <tpbt1_token>`.
- `node local.mjs 8799` starts the same HTTP handlers on loopback with **no allowlist** and in-memory storage. Use synthetic data only. Pass port 0 to print an ephemeral port. Do not expose this service publicly.
- `wrangler deploy --dry-run` bundles the Worker without deploying it. On Mac, also run `ios/Cantrip/check.sh` from the repository root.

## Provisioning

Generate 32 random bytes per invitation on a trusted device. Store the lowercase 64-character hex representation without a newline in the Cantrip support folder under `Account/invite` (private directory, owner-only file). Keep this file off shared storage. The SHA-256 hex digest of its UTF-8 text identifies the account. The Worker secret `ACCOUNTS` contains only approved digests separated by commas. Preserve existing approved digests when changing that secret. Never put raw invitations, bearer tokens or pairing codes in URLs, source, logs or command-line arguments.

## Upgrade and boundaries

Deploy the Worker before updating clients. Existing accounts continue on `/v1` until **either** enrolled device migrates. The first migration atomically disables v1 for that account, invalidates pending pairings, and preserves both legacy identities, encrypted credentials and original library objects. Update the other device before rotating keys or remove it if lost. An unmigrated legacy identity can register its public key only using its original bearer, and only before rotation. Older clients cannot reconnect after migration.

- On `/v2`, the service hashes each independently generated device token. Every enrolled device can invite, approve, share, revoke and delete. The invitation used to create an account cannot replace a registered peer. A pairing challenge is single-use, expires after five minutes and binds approval to the issuing device and the requested identity and public key. Compare fingerprints before approving.
- Each device receives only its own wrapped account keys. Revoking a peer replaces all remaining grants and encrypted provider credentials together, advances the key generation and cancels outstanding invitations and reservations. Writes from an old generation are rejected. Revoking cannot erase prior downloads: rotate exposed credentials at the provider.
- The service stores encrypted objects and sees pseudonymous identifiers, public keys, sizes and timing. New accounts use opaque provider slots. Migrated accounts retain v1 provider labels and legacy source namespaces for compatibility. Only clients authenticate and decrypt content; the server validates framing and authorization. The private beta has no independent security assessment, rollback protection against a hostile storage operator, or lost-key recovery.
- Each source publishes its own completed manifests after encrypted audio chunks. List pages omit the requesting device’s originals. Reservations account for other ongoing transfers; unreferenced chunks can persist until retry or deletion. See [user controls](../docs/cantrip-account.md).
