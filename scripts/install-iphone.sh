#!/bin/bash
# Signed development install. Only uses the Apple Account already in Xcode.
# No device names, IDs or credentials are copied into the project.
set -euo pipefail
cd "$(dirname "$0")/../ios/Cantrip"

fail() { printf '%s\n' "$*" >&2; exit 1; }
mode=${1:---check}
case "$mode" in
    --check|--install) ;;
    *) fail "Use --check or --install" ;;
esac

if [[ -z "${DEVELOPER_DIR:-}" && -d /Applications/Xcode.app/Contents/Developer ]]; then
    export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
fi
xcrun --sdk iphoneos --show-sdk-path >/dev/null 2>&1 ||
    fail "Install Xcode 26 or later, open it once and install iOS support. Command Line Tools alone lack the iPhone SDK."
xcrun --find devicectl >/dev/null 2>&1 || fail "Install Xcode device support."
if [[ ! -f Cantrip.xcodeproj/project.pbxproj ]]; then
    command -v xcodegen >/dev/null || fail "Install XcodeGen or use the generated project kit."
    xcodegen generate
fi

umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
xcrun devicectl list devices --json-output "$work/devices.json" --quiet ||
    fail "Can’t read Xcode devices. Check pairing in Xcode."
device=$(python3 - "$work/devices.json" <<'PY'
import json, sys
from pathlib import Path
devices = json.loads(Path(sys.argv[1]).read_text())["result"]["devices"]
phones = [device for device in devices
          if device.get("hardwareProperties", {}).get("deviceType") == "iPhone"
          and device.get("connectionProperties", {}).get("transportType") == "wired"
          and device["connectionProperties"].get("pairingState") == "paired"]
if len(phones) != 1:
    sys.exit("Connect exactly one iPhone by cable. Unlock it and trust this Mac.")
phone = phones[0]
if phone["deviceProperties"].get("developerModeStatus") != "enabled":
    sys.exit("Enable Developer Mode in Settings → Privacy & Security and restart the iPhone.")
if int(phone["deviceProperties"].get("osVersionNumber", "0").split(".")[0]) < 26:
    sys.exit("Cantrip requires iOS 26 or later.")
print(phone["hardwareProperties"]["udid"])
PY
)
# Respect a personal bundle identifier chosen in Xcode. The name on a
# signing certificate can include a personal identifier unrelated to the team.
xcodebuild -project Cantrip.xcodeproj -scheme Cantrip -configuration Debug \
    -destination 'generic/platform=iOS' -showBuildSettings -json > "$work/settings.json"
setting() {
    python3 -c 'import json,sys; print(next((x["buildSettings"].get(sys.argv[1],"") for x in json.load(sys.stdin) if x["target"] == "Cantrip"),""))' "$1" < "$work/settings.json"
}
team=${CANTRIP_TEAM:-$(setting DEVELOPMENT_TEAM)}
[[ "$team" =~ ^[A-Z0-9]{10}$ ]] || fail "Choose your development team for Cantrip and CantripWidgets in Xcode, or provide CANTRIP_TEAM."
bundle=${CANTRIP_BUNDLE_ID:-$(setting CANTRIP_BUNDLE_ID)}
[[ "$bundle" =~ ^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$ ]] || fail "Invalid app identifier."
if [[ "$mode" == --check ]]; then
    echo "Found the iOS SDK, one paired iPhone and a team. Use --install to sign and install."
    exit 0
fi
xcodebuild -quiet -project Cantrip.xcodeproj -scheme Cantrip -configuration Debug \
    -destination "platform=iOS,id=$device" -derivedDataPath "$work/build" \
    -allowProvisioningUpdates -allowProvisioningDeviceRegistration \
    CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM="$team" CANTRIP_BUNDLE_ID="$bundle" build
app="$work/build/Build/Products/Debug-iphoneos/Cantrip.app"
codesign --verify --deep --strict "$app"
[[ "$(plutil -extract CFBundleIdentifier raw "$app/Info.plist")" == "$bundle" ]] ||
    fail "Unexpected signed app identifier."
xcrun devicectl device install app --device "$device" "$app" --quiet
echo "Installed Cantrip. Open it on the iPhone to grant microphone access and make a test note."
