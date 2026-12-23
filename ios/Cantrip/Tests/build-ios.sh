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
python3 Tests/check-privacy.py "$app"
python3 - "$app/Info.plist" <<'PYTHON'
import plistlib, sys
with open(sys.argv[1], "rb") as info:
    info = plistlib.load(info)
if info["UIDeviceFamily"] != [1]:
    sys.exit("Unexpected device families in the iPhone app")
# iOS refuses a task that isn't listed, and then a waiting note never wakes Cantrip.
source = open("App/Wakeups.swift").read()
if not {"fetch", "processing"} <= set(info["UIBackgroundModes"]) or not all(
        f'"{name}"' in source for name in info["BGTaskSchedulerPermittedIdentifiers"]):
    sys.exit("Background tasks don't match the app")
PYTHON
xcodegen generate --spec keyboard.yml
xcodebuild -quiet -scheme Cantrip -project CantripKeyboardDemo.xcodeproj \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath "$work/phone" build
