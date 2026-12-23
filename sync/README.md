# Cantrip sync service

The private beta uses one SQLite Durable Object per account and one private R2 bucket, separate from the marketing site. Production requires the existing namespace, the bucket and the approved invitation allowlist. Keep observability, workers.dev, preview URLs and public access to the bucket disabled.

## What is stored where

- **Audio is in R2.** Devices cut a recording into 512 KiB blocks and encrypt them. The service stores the encrypted bytes under random names that show neither the account nor the recording.
- **Everything else is in the account’s own SQLite database:** transcripts, settings, wrapped keys, devices and a short row for each audio block. Audio stored before R2 stays there and still plays. Accounts still on `/v1` keep all their audio there, up to 1 GB.
- **Only invited accounts can store anything.** The Worker checks `ACCOUNTS` before a request can store or read anything. Someone who installs Cantrip without an invitation can’t create an account here, so their recordings never reach this service.
- **An app that gets a 403 forgets its keys.** Only a removed device, a deleted account and an account that was never created here get one. If an account falls off `ACCOUNTS`, if its data is missing, or if `ACCOUNTS` isn’t set, its devices get a 503 and wait.
- **The limit for each account** is `ACCOUNT_LIMIT_GB` in `wrangler.jsonc`, a whole number of GB. It is 1 GB if the variable is missing or invalid. A full account refuses uploads, and originals stay on the device.
- **An account can send 400,000 blocks a month**, up to about 200 GB, even if it is deleted and created again. After that the app says “Account storage is full” and sends no new recordings until the next month (UTC). The number is `uploadLimit` in `api.mjs`.
- **Deleting an account** cuts off every device at once. An alarm then deletes its audio in batches and carries on after an interruption until none is left. A block whose upload was cut short is cleared the same way within about an hour.

## Cost

From the [R2 price page](https://developers.cloudflare.com/r2/pricing/) on 22 December 2026: the first 10 GB are free, then each GB costs $0.0185 a month. R2 subscriptions started before 2027 pay $0.015 until 15 March 2027.

| Audio stored | Each month | At the earlier price |
| --- | --- | --- |
| 10 GB | $0 | $0 |
| 100 GB | $1.67 | $1.35 |
| 1,000 GB | $18.32 | $14.85 |

Each block is one write. The first million writes a month are free, about 500 GB of audio, then a million cost $4.50. The first ten million reads a month are free, and there is no charge for data transfer or deletion. These figures assume that nothing else in the Cloudflare account uses R2, and leave out the Workers plan.

Even from a script, one account’s uploads can’t cost more than about $20 a month, plus storage. Other requests have no limit, so set a [budget alert](https://developers.cloudflare.com/billing/manage/budget-alerts/) for the Cloudflare account. A [spending limit](https://developers.cloudflare.com/billing/manage/spend-management/) for Durable Objects is safe here, because devices wait and keep their keys, but it stops everything in the Cloudflare account that uses them. Don’t set one for Workers: Cloudflare doesn’t say which status its error page has, and a 403 would make devices forget their keys.

## Local verification

From this directory with Node 22.13+:

- `node --test api.test.mjs` checks both protocols, migration, audio storage and HTTP dispatch with disposable SQLite storage and an in-memory bucket.
- `npm ci && npm test` also runs Tear against the real handler with 100 generated peer histories. Replay a reported failure with `node tear.mjs <tpbt1_token>`.
- `node local.mjs 8799` starts the same HTTP handlers on loopback with **no allowlist** and in-memory storage. Set `ACCOUNT_LIMIT_GB` to try another limit. Use synthetic data only. Pass port 0 to print an ephemeral port. Do not expose this service publicly.
- `wrangler deploy --dry-run` bundles the Worker without deploying it. On Mac, also run `ios/Cantrip/check.sh` from the repository root.

## Provisioning

Generate 32 random bytes per invitation on a trusted device. Store the lowercase 64-character hex representation without a newline in the Cantrip support folder under `Account/invite` (private directory, owner-only file). Keep this file off shared storage. The SHA-256 hex digest of its UTF-8 text identifies the account. The Worker secret `ACCOUNTS` contains only approved digests separated by commas. Preserve existing approved digests when changing that secret. Never put raw invitations, bearer tokens or pairing codes in URLs, source, logs or command-line arguments.

Before withdrawing an invitation, delete the account from one of its devices. Once its digest is off the list, the service refuses that too, and its recordings stay in R2. If a digest was removed by mistake, put it back: the devices kept their keys and sync again.

## Deploy, check and roll back

Deploy the Worker before updating clients. Installed apps keep working. Run these commands in this directory.

1. The Cloudflare account needs an R2 subscription. If it has none, its owner adds one in the dashboard under **Storage & databases → R2**.
2. Create the bucket once with `npx wrangler r2 bucket create cantrip-recordings`. Its binding is already in `wrangler.jsonc`, so decline if Wrangler offers to add one.
3. Run `npm ci && npm test`, then `npx wrangler deploy --dry-run`. It should list `VAULT`, `RECORDINGS` and `ACCOUNT_LIMIT_GB`.
4. Note the commit that the service was last deployed from, in case you need to go back. `npx wrangler deployments list` shows the date and message of each deployment. Then run `npx wrangler deploy --message "git:$(git rev-parse HEAD)"`, so that the list names the commit from now on.
5. Wait five minutes, because an account in use can keep running the older code until then. On an updated device, `cantrip account status --json` should show `"limit":100000000000`. Share a short recording from one device and play it on another. The bucket’s page in the dashboard should list at least one object.

To roll back, check out the commit from step 4 and run `npx wrangler deploy` in this directory. A deploy keeps the current `ACCOUNTS`. Don’t use `wrangler rollback`, which also brings back the older `ACCOUNTS`: apps of anyone invited since would forget their keys, so their recordings could be lost for good, and withdrawn invitations would work again.

Deploying the older commit loses nothing, and deploying this version again restores everything. Until then, a Worker from before R2:

- Syncs transcripts and settings, and plays audio stored in SQLite.
- Can’t play audio stored in R2. The app says “Could not verify encrypted account data.”
- Stores new audio in SQLite, and refuses every upload, including transcripts, once the account holds more than 1 GB.
- Leaves audio in R2 when an account is deleted. Once this version is back, the next request for that account deletes it. If no device is left to make one, create the account again with its invitation.
- Makes devices forget their keys if their account falls off `ACCOUNTS`.

If only the space or cost is a problem, don’t roll back. Lower `ACCOUNT_LIMIT_GB` and deploy: stored audio still plays, and new uploads stop at the lower limit. Never delete the bucket or give it an expiry rule, because accounts still point to what is in it.

## Upgrade and boundaries

Existing accounts continue on `/v1` until **either** enrolled device migrates. The first migration atomically disables v1 for that account, invalidates pending pairings, and preserves both legacy identities, encrypted credentials and original library objects. Update the other device before rotating keys or remove it if lost. An unmigrated legacy identity can register its public key only using its original bearer, and only before rotation. Older clients cannot reconnect after migration.

- On `/v2`, the service hashes each independently generated device token. Every enrolled device can invite, approve, share, revoke and delete. The invitation used to create an account cannot replace a registered peer. A pairing challenge is single-use, expires after five minutes and binds approval to the issuing device and the requested identity and public key. Compare fingerprints before approving.
- Each device receives only its own wrapped account keys. Revoking a peer replaces all remaining grants and encrypted provider credentials together, advances the key generation and cancels outstanding invitations and reservations. Writes from an old generation are rejected. Revoking cannot erase prior downloads: rotate exposed credentials at the provider.
- The service stores encrypted objects and sees pseudonymous identifiers, public keys, sizes and timing. New accounts use opaque provider slots. Migrated accounts retain v1 provider labels and legacy source namespaces for compatibility. Only clients authenticate and decrypt content; the server validates framing and authorization. The private beta has no independent security assessment, rollback protection against a hostile storage operator, or lost-key recovery.
- Each source publishes its own completed manifests after encrypted audio chunks. List pages omit the requesting device’s originals. Reservations account for other ongoing transfers; blocks of an unfinished recording stay until it is sent again or the account is deleted. See [user controls](../docs/cantrip-account.md).
