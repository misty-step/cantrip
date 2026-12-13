# Native behavior on each platform

Prioritize macOS and Linux with a native Windows path. Keep useful controls and semantics consistent. Explain unsupported capabilities and provide a usable alternative. Discover devices without waking displays. Initialize keyboard handling on the main thread before listeners. Avoid blocking capture on rendering, slow storage, model loading or pasting. Suspend or quit cleanly with an interrupted take still recoverable.

On macOS clearly explain Microphone and Accessibility access, menu bar operation and insertion permissions. On Linux support X11 and standard Wayland portals with an explicit clipboard fallback, no privileged input devices or compositor-specific requirement. On Windows support the tray, startup and ordinary user privileges on x64 and ARM64. Respect keyboard layouts and input methods. Keep each OS's settings isolated from other apps. Keep release builds reproducible and installers verifiable.

## iPhone

The [mobile intent](ios.md) covers the standalone app and keyboard. The following describes the eventual target beyond the source preview.

Support long-form dictation in the app without requiring a keyboard extension. A user can record with the screen locked, stop, review the original and edited text, retry a failed stage and copy or share a chosen version. Make microphone ownership visible. If the system interrupts recording, explain the gap and preserve the playable prefix. Recover completed work on relaunch. Give the user the same control over local retention, export and separate speech and editing providers as on desktop.

An optional keyboard can insert the chosen result once in the intended field. Never make an extension the sole owner of a recording or credentials. If the keyboard disappears, access is denied or a field rejects extensions, leave the text available in the app. Keep the filaments and recording feedback recognizable at phone sizes without compromising VoiceOver, text scaling or reduced motion.

## Distribution

Describe availability separately for each OS, architecture and version. The website, GitHub description, release notes and install guide must agree. Distinguish a source build from a verified package and a proposed platform from an available app. Link each published build to its own checksums, installation instructions and known limitations. Keep older downloads identifiable after redesigns.

Keep a public index at `https://cantrip.mistystep.io/releases`. It must link directly to the published version on GitHub and pair each download with the correct checksum. Someone following a link from a previous release should still reach its own instructions, checksums and evidence. Preserve the published evaluation report at its original address. The public pages and the site's health response must identify the same source revision so an operator can verify a deployment or rollback.

## Verification

On each target, install and upgrade under an ordinary account. Exercise keyboard layout changes, a Bluetooth route change, suspend and wake, absent permissions, clipboard contention and Quit during a take using controlled fixtures. Record any unsupported capability and confirm its explanation. Prove setup does not require an upstream installation.

On an iPhone, record a 45-minute take through screen lock. Interrupt a second take with a call and reopen it after termination. Verify the saved duration, last words, editing retry, export, offline recovery and explicit insertion after a keyboard restart. Verify copy and share with the extension absent. Require evidence on real devices before advertising support.
