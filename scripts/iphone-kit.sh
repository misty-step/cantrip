#!/bin/bash
# A portable unsigned Xcode project built only from committed, public files.
set -euo pipefail
cd "$(dirname "$0")/.."
out="$PWD/dist/iphone"
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git archive --format=tar --prefix=Cantrip/ HEAD LICENSE docs/cantrip-ios-plan.md docs/cantrip-account.md docs/cantrip-testflight.md intent/ios.md intent/account.md \
    docs/images/iphone-{record,connections,account,library,shared-note,action-button}.png docs/images/iphone-action-button.mp4 \
    docs/images/mac-account-{light,dark}.png tests/golden/rune-cantrip-history-phone-{light,dark}.png scripts/{test-,}cantrip-files.py scripts/iphone-kit.sh \
    rust-toolchain.toml Cargo.lock crates/account ios/Cantrip scripts/install-iphone.sh resources/english-openers.txt assets/icons/cantrip-currents.png \
    assets/fonts/ibm-plex-sans-latin-{400,600}-normal.ttf \
    assets/fonts/ibm-plex-mono-latin-400-normal.ttf \
    assets/fonts/instrument-serif-latin-400-{normal,italic}.ttf \
    site/cantrip/manaburn/fonts/OFL-{IBMPlex,InstrumentSerif}.txt | tar xf - -C "$work"
git rev-parse HEAD > "$work/Cantrip/Revision.txt"
# Resolve only the account crate, preserving its pinned workspace versions.
cd "$work/Cantrip"
mv Cargo.lock crates/account/
cargo metadata --manifest-path crates/account/Cargo.toml --format-version 1 >/dev/null
cd ios/Cantrip
xcodegen generate
plutil -lint build/*.plist App/PrivacyInfo.xcprivacy
if grep -REq '/Users/|DEVELOPMENT_TEAM = ' Cantrip.xcodeproj; then
    echo "Unexpected absolute path or signing team" >&2
    exit 1
fi
cd ../..
cat > "Start Here.txt" <<'END'
Cantrip for iPhone

Updating an existing installation? Close any older Cantrip project in Xcode.
Open the project inside this newly extracted folder. Keep the same team and
bundle identifier and run it over your existing app. Keep your notes in place.

Open ios/Cantrip/Cantrip.xcodeproj in Xcode 26 or later. Choose the Cantrip scheme.
Install stable Rust with rustup (https://rustup.rs) before building.
The app builds its shared account library with Cargo and rustup. The first
build downloads the Rust target and pinned dependencies. No XcodeGen needed.

For a phone, add your Apple Account in Xcode Settings. Choose your team under
Signing & Capabilities for both Cantrip and CantripWidgets. If the app identifier
is taken, change CANTRIP_BUNDLE_ID in the project build settings to a unique
personal identifier. Keep using the same identifier for updates.

Connect an unlocked iPhone running iOS 26 or later. Trust the Mac, choose the
phone as the destination and enable Developer Mode when prompted. Press Run.
For Simulator, choose an iPhone running iOS 26 or later.

Tap Record once to allow the microphone, then stop the recording. Tap the
person icon and open Action button to check permissions. In iPhone Settings,
choose Action Button → Shortcut → Choose a Shortcut → Cantrip → Toggle recording.
Hold to start a note. Hold again to save it.

Use test notes until device checks pass. Read docs/cantrip-ios-plan.md for the
checklist, optional providers, copies in Files and recovery.
END
cd ..
ditto -c -k --norsrc --noextattr --keepParent Cantrip "$work/Cantrip-iPhone-Xcode.zip"
unzip -tqq "$work/Cantrip-iPhone-Xcode.zip"
mv "$work/Cantrip-iPhone-Xcode.zip" "$out/"
echo "Built dist/iphone/Cantrip-iPhone-Xcode.zip"
