#!/bin/bash
# Isolated, unsigned device build plus one disposable iPhone. Never select a
# connected phone or reuse an operator simulator. No microphone or network data.
set -euo pipefail
cd "$(dirname "$0")/.."
proof="${1:?Supply an absolute output directory}"
mkdir -p "$proof"
work=$(mktemp -d)
phone=""
cleanup() {
    if [[ -n "$phone" ]]; then
        xcrun simctl shutdown "$phone" || true
        xcrun simctl delete "$phone" || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT
xcodegen generate
xcodebuild -quiet -scheme Cantrip -project Cantrip.xcodeproj -configuration Release \
    -destination 'generic/platform=iOS' -derivedDataPath "$work/device" CODE_SIGNING_ALLOWED=NO build
app="$work/device/Build/Products/Release-iphoneos/Cantrip.app"
plutil -lint "$app/PrivacyInfo.xcprivacy"
test -f "$app/PrivacyInfo.xcprivacy"
test "$(plutil -extract CFBundleIdentifier raw "$app/Info.plist")" = io.mistystep.cantrip.mobile
xcodegen generate --spec keyboard.yml
xcodebuild -quiet -scheme Cantrip -project CantripKeyboardDemo.xcodeproj \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath "$work/phone" build
# Generate the canonical standalone project last. Both projects write the app plist.
xcodegen generate
runtime=$(xcrun simctl list runtimes --json | python3 -c '
import json, sys
ios = [r for r in json.load(sys.stdin)["runtimes"] if ".iOS-" in r["identifier"] and r["isAvailable"]]
print(max(ios, key=lambda r: tuple(map(int, r["version"].split("."))))["identifier"])')
phone=$(xcrun simctl create CantripTests com.apple.CoreSimulator.SimDeviceType.iPhone-16-Pro "$runtime")
xcrun simctl boot "$phone"
xcrun simctl bootstatus "$phone" -b
xcodebuild -quiet -scheme Cantrip -project Cantrip.xcodeproj -configuration Debug \
    -destination "platform=iOS Simulator,id=$phone" -derivedDataPath "$work/phone" build
sim="$work/phone/Build/Products/Debug-iphonesimulator/Cantrip.app"
xcrun simctl install "$phone" "$sim"
xcrun simctl launch "$phone" io.mistystep.cantrip.mobile
sleep 4
xcrun simctl io "$phone" screenshot "$proof/launch.png"
xcrun simctl terminate "$phone" io.mistystep.cantrip.mobile
ditto -c -k --keepParent "$sim" "$proof/Cantrip-Simulator.zip"
xcodebuild -quiet test -scheme Cantrip -project Cantrip.xcodeproj -configuration Debug \
    -destination "platform=iOS Simulator,id=$phone" -derivedDataPath "$work/phone" \
    -parallel-testing-enabled NO -resultBundlePath "$work/Review.xcresult" || failed=1
if [[ -d "$work/Review.xcresult" ]]; then
    xcrun xcresulttool export attachments --path "$work/Review.xcresult" --output-path "$proof/walkthrough"
fi
exit "${failed:-0}"
