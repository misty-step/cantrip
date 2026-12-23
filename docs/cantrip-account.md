# Connect Cantrip on Linux, Mac and iPhone

You can keep using Cantrip without an account. In the private beta, **every connected device can add or remove any other device, manage keys and delete the account**. Connect only devices you control. No email, password reset or primary computer is involved. Create a sign-in key or keep a second device connected, and keep your originals.

## Sign in with your key

A sign-in key joins a new device by itself. You don’t need another device nearby.

1. On any connected device, open Account and choose **Create sign-in key**. Save it in your password manager. Cantrip shows it once.
2. On a new device, open Account, paste the key and choose **Join**. On iPhone you can scan it instead.

**Anyone who has the key can join your account and read what it shares.** Treat it like a password. It appears as **Sign-in key** in the Devices list. Remove it there if it leaks: that stops the key and changes the encryption key, but devices that already joined stay until you remove them too. Then create another.

## Join with a device you already use

1. On a connected device, open **General → Account** on desktop or **Connections → Cantrip account** on iPhone. Choose **Add device**.
2. Within five minutes, open Account on the new device. Scan the QR code on iPhone or transfer the pairing code privately and paste it into Cantrip. Don’t put it in a message, screenshot or shell command.
3. Compare all 12 characters on both screens. If they match, approve on the first device. Otherwise cancel and start again. Check the names shown in Devices to identify each one.
4. Choose **Sync now** for an immediate refresh. Open History on desktop or the notes list on iPhone. Search for shared text, copy a version or choose Recording to retrieve the WAV. Incoming notes are read-only and are never automatically transcribed or uploaded again.

For a new account, choose **Create account** and use your private beta invitation. Accounts start empty. Connecting a new device grants access to **previously shared** content, but doesn’t turn on cloud processing, export local keys or upload local recordings. Your vocabulary and model choices do join the account; see below.

## What every device shares

Connecting a device merges these with the account, encrypted, with no switch to turn on. Any device can change them.

- **Vocabulary.** Terms, their “sounds like” spellings and simple word replacements. Words from every device are combined. Removing a word removes it everywhere.
- **Model choices.** Transcription and cleanup providers, models, language and the reasoning effort chosen for each model. When a device joins, the account’s existing choices win. iPhone uses these choices but can’t edit them.
- **Preferences on Linux and Mac.** Cleanup, Chinese script and spacing, indicator style, sounds, typing speed and vocabulary boost.

If two devices change the same item, the latest change wins. Changes made offline are sent later.

These stay on each device: permission to use the cloud, window context, voice editing, custom prompts, microphone, hotkeys and file paths. A shared model choice never turns on cloud processing.

For names Cantrip mishears, add each once on any device: `cantrip vocabulary add Manaburn --sounds-like "mana burn"`.

## Choose what to share

- **API keys.** Save Gemini or OpenRouter in Cantrip, then choose **Share key** in Account. All connected devices can spend from that provider balance. A local key takes priority. Choose **Update** after replacing the saved key. Cantrip won’t automatically export environment variables or helper credentials. **Stop sharing** prevents future retrieval. To invalidate copies, rotate the key with the provider.
- **Notes.** Each device chooses separately: off, new recordings from now on, or all completed recordings. Sending includes the original WAV, available transcripts, titles and edits. A finished meeting recorded on a computer goes as one note: its title, its transcript with names and times, its summary if it has one, and both sides of the call in one WAV. Sending excludes prompts, app context and diagnostics. Desktop uploads require the local archive. Deleting a dictation or meeting on a computer, or a note on iPhone, also deletes its account copy the next time that device syncs, along with downloads of it on your other devices. Copies stay in the account when a recording expires or when you clear History.
- **Availability.** On iPhone, a finished note leaves by itself, also while Cantrip is closed or the phone is locked. See [how a note leaves the phone](cantrip-ios-plan.md#a-note-leaves-by-itself). On a computer, keep the app running. An open app checks about every 15 seconds when idle. A large recording can take minutes. Newer notes go first, and audio is sent for about 20 seconds at a time, so a long upload doesn’t hold up the rest. Account shows the space used and your limit, which includes upload overhead. Storage limits and network outages don’t remove local originals. Previously retrieved notes can be read offline.

## Lost device or new computer?

Check its name against the Devices list. Choose **Remove** on a remaining device. This cuts off future requests and changes the encryption key. It cannot erase prior downloads or credentials. Replace any exposed keys at the provider, then share the replacements.

Leaving or forgetting the account locally works offline and only clears access here. It doesn’t revoke a lost device. **Delete account** cuts off every device at once, then removes the active service data for everyone, not local originals or exports. The hosting provider may retain recovery snapshots. Your sign-in key still lets you back in after every device is gone. Without the key or a connected device, nobody can recover the account, including us.

## From the terminal

Run `cantrip account --help` on Linux or Mac. Use `--json` for structured output. Never log the result of `pair`.

| Task | After `cantrip account` |
| --- | --- |
| Start with a private invitation | `create --stdin` (pipe from a protected source), or `create` with Account/invite |
| Invite another device | `pair` or `pair --qr` |
| Create a sign-in key, or join with one | `key`, `sign-in` (pipe the key through standard input) |
| Join | `pair --join` (pipe the pairing code through standard input) |
| Check the displayed codes, approve on the inviter | `status`, then `approve FINGERPRINT` |
| Check access or cancel a code | `devices`, `cancel` |
| Manage keys | `keys`, `keys share Gemini`, `keys revoke OpenRouter` |
| Share words and choices now | `sync` |
| Upload completed notes | `send new`, `send all` or `send off`, then `sync` |
| Search shared notes or download audio | `library QUERY`, `audio NOTE_ID` |
| Remove access | `revoke DEVICE_ID` with the full ID from devices, or `leave` locally |

To replace a shared provider key directly, pipe it from a protected source to `keys share OpenRouter --stdin` or `keys share Gemini --stdin`. No provider key is printed.

## Storage and upgrades

Apple devices use Keychain. Linux uses Secret Service where available. On a minimal desktop without it, Cantrip protects its encrypted vault and separate local key with owner-only permissions. Anyone who can read both files can unlock it. Use disk encryption and protect your login and backups. Shared recordings downloaded on request are readable WAV files.

Update **all** devices before connecting to an older Mac–iPhone account. The first upgraded device moves the account to the new protocol. Older builds can’t sync afterward. Existing shared keys and notes remain. Update the second device or remove it if lost before removing anyone else. Local sending starts off again. Choose new notes to avoid publishing old takes twice.

Update the sync service before the apps. An updated app on an older service still syncs recordings, but reports sync as unavailable because it can’t save vocabulary and choices. Earlier apps on the updated service keep working and ignore them.

Your device encrypts recordings, transcripts, settings and keys before sharing them. Recordings are kept in Cloudflare R2, and the rest in the account’s own database at Cloudflare. Only invited accounts can store anything there. Without an account, Cantrip sends nothing to this service.

The service sees pseudonymous identifiers, device public keys, encrypted copies, sizes and timing. Older accounts retain previous provider labels. See the [service guide](../sync/README.md) for private beta setup and local tests. The packaged v3.8.2 apps predate this feature.
