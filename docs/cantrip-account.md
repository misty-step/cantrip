# Pair your Mac and iPhone

Cantrip works without an account. The private beta connects **one Mac and one iPhone** with 1 GB of shared storage. Your Mac holds the account key. There’s no password reset, so keep your originals and keep access to this Mac.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/mac-account-dark.png">
  <img src="images/mac-account-light.png" alt="The Cantrip account window on Mac before pairing" width="480">
</picture>

## Connect

1. On an invited Mac, open **General → Account → Create Cantrip account**. Choose **Pair iPhone**.
2. Open Cantrip on the iPhone. From the notes list, tap the person icon at the top left, then **Cantrip account → Scan Mac code**. Allow the camera and scan the QR code in Cantrip. It expires after five minutes.
3. Check all eight characters on both screens. Approve on the Mac only if they match. If you see a different code, cancel and start over.

<img src="images/iphone-account.png" alt="Pair with your Mac in Connections on iPhone" width="260">

A new account shares nothing. A replacement phone can read notes already stored in the account. To pair a different phone, disconnect the old one on your Mac first.

## Use a key on both devices

Open **General → API keys** to save a key on the Mac. In **Account**, choose **Share key** beside Gemini or OpenRouter and confirm. On the phone, **Connections** will show **From Mac** after the next sync. You can use **Sync now** on both devices to refresh immediately.

Only keys saved in Cantrip’s own Mac Keychain entry can be shared. Shell variables, credential helpers and older services are excluded. A phone key saved separately takes priority. Removing that local key makes a shared key available again. Choose **Update** on the Mac to send a replacement.

Sharing a key lets this phone spend against the same provider balance. It does not turn on automatic cloud transcription or editing. Use the action in a note to send audio or text. The phone keeps the shared key in memory and clears it on backgrounding. **Stop sharing** prevents future retrieval. To invalidate any copies, rotate the key with the provider.

## Choose your notes

Choose **Send new notes only** on either device to send completed recordings made there from now on. To send older ones too, choose **Include existing notes** and confirm. Repeat on the other device if you want both directions. Leave both off for keys alone.

- On Mac, open **History** and search for a phone note. Copy the version you want. **Recording** opens the shared note with its WAV download. Hold **Paste Last** to select a phone transcript directly. Tapping still uses your last local result.
- On iPhone, open the notes list. Mac dictations appear by date with a **Mac** label. Search a title or any text version, then choose **Copy**, **Share** or **Download WAV**. The original stays with the device that recorded it. Shared entries are read-only.
- While paired, Cantrip checks about every 15 seconds when idle and active. Keep the phone app open. A large recording may take several minutes to upload before it appears. **Sync now** checks immediately. If an upload is running when an edit finishes, Cantrip checks again afterward.
- Cantrip sends the original WAV and named text versions, including available phone titles. Mac dictations need the local archive enabled. Meetings, unfinished recordings, prompts, app context, receipts, logs, shortcuts and settings stay out. **Copies in Files** remains a separate, readable export.
- The beta limits the account to 1 GB of encrypted note storage including per-object overhead. Text and the list of audio chunks must fit a 610 KB manifest per note. A full account or connection failure leaves local originals intact. Completed chunks count toward the limit and can be reused on retry. Keep a separate backup.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../tests/golden/rune-cantrip-history-phone-dark.png">
  <img src="../tests/golden/rune-cantrip-history-phone-light.png" alt="Mac History showing the raw and cleaned versions of an iPhone voice note" width="760">
</picture>

## Disconnect or delete

**Stop sending notes** stops uploads from that device. Local deletion leaves shared copies in place. **Disconnect iPhone** revokes access and removes the shared credentials. It hides shared notes on the Mac. Account copies remain available for the next approved phone. **Forget on this phone** removes local account access only. If the phone is lost, disconnect it on the Mac and rotate provider keys.

**Delete account** on the Mac removes active service data for both devices. Local originals and copies already downloaded or exported remain. The hosting provider may retain recovery snapshots for [up to 30 days](https://developers.cloudflare.com/durable-objects/api/sqlite-storage-api/#point-in-time-recovery).

## What the service can see

Content is encrypted on the sending device and authenticated when opened. The service receives encrypted notes, encrypted provider credentials and a wrapped account key. It can see a pseudonymous account identifier, device roles, which providers are shared, sizes, timing and network metadata. It does not need your email, transcript, provider key or encryption key in plaintext.

If pairing stalls, reopen the account screen. If the Mac shows a paired phone but the iPhone didn’t finish, disconnect it on the Mac and scan a fresh code. If you lose access to your Mac Keychain, there is no server-side recovery of the encryption key.
