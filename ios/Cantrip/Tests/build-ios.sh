#!/bin/bash
# Compile the device release and the separate keyboard demo without signing.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
xcodegen generate
xcodebuild -quiet -scheme Cantrip -project Cantrip.xcodeproj -configuration Release \
    -destination 'generic/platform=iOS' -derivedDataPath "$work/device" CODE_SIGNING_ALLOWED=NO build
app="$work/device/Build/Products/Release-iphoneos/Cantrip.app"
plutil -lint "$app/PrivacyInfo.xcprivacy"
test -f "$app/PrivacyInfo.xcprivacy"
test "$(plutil -extract CFBundleIdentifier raw "$app/Info.plist")" = io.mistystep.cantrip.mobile
test -f "$app/PlugIns/CantripWidgets.appex/Info.plist"
xcodegen generate --spec keyboard.yml
xcodebuild -quiet -scheme Cantrip -project CantripKeyboardDemo.xcodeproj \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath "$work/phone" build
