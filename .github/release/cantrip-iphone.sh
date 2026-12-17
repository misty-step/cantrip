#!/usr/bin/env bash
# The archive step has no credentials. The uploader only needs this trusted
# script, a verified archive and the protected TestFlight environment.
set -euo pipefail
umask 077
fail() { echo "$*" >&2; exit 1; }
mode=${1:-}
dir=${2:?Supply an absolute directory outside the workspace}
[[ "$dir" = /* ]] || fail 'Use an absolute path'
number=${3:?Supply a unique numeric build number}
[[ "$number" =~ ^[1-9][0-9]{0,8}$ ]] || fail 'Invalid build number'
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
bundle=io.mistystep.cantrip.mobile
archive="$scratch/Cantrip.xcarchive"
case "$mode" in
    archive)
        [[ ! -e "$dir" ]] || fail 'Use a new output directory'
        cd "$(dirname "$0")/../../ios/Cantrip"
        xcodegen generate
        xcodebuild -quiet archive -scheme Cantrip -project Cantrip.xcodeproj \
            -configuration Release -destination 'generic/platform=iOS' \
            -derivedDataPath "$scratch/derived" -archivePath "$archive" \
            CURRENT_PROJECT_VERSION="$number" CANTRIP_REVISION="$(git rev-parse HEAD)" CODE_SIGNING_ALLOWED=NO
        ;;
    verify|upload)
        [[ "$(<"$dir/SHA256SUMS")" =~ ^[a-f0-9]{64}\ \ Cantrip.zip$ ]] || fail 'Unexpected manifest'
        digest=$(shasum -a 256 "$dir/SHA256SUMS" | cut -d' ' -f1)
        if [[ $mode == upload ]]; then
            [[ $digest == "${CANTRIP_MANIFEST_SHA256:?Missing trusted manifest digest}" ]] || fail 'Manifest mismatch'
        fi
        (cd "$dir"; shasum -a 256 -c SHA256SUMS)
        ditto -x -k "$dir/Cantrip.zip" "$scratch"
        ;;
    *) fail 'Expected archive, verify or upload' ;;
esac
app="$archive/Products/Applications/Cantrip.app"
if [[ $mode == upload ]]; then
    : "${GITHUB_SHA:?Missing source revision for upload}"
fi
python3 - "$app" "$bundle" "$number" "${GITHUB_SHA:-}" <<'PY'
import plistlib, sys
from pathlib import Path
app = Path(sys.argv[1])
expected, number, commit = sys.argv[2:]
widget = app / "PlugIns" / "CantripWidgets.appex"
def read(file):
    with file.open("rb") as f: return plistlib.load(f)
if list(app.parent.glob("*.app")) != [app] or list(app.rglob("*.appex")) != [widget]:
    sys.exit("Unexpected product or extension")
info = read(app / "Info.plist")
revision = info["CantripRevision"]
if commit and revision != commit:
    sys.exit("Archive revision does not match the workflow")
if len(revision) != 40 or any(c not in "0123456789abcdef" for c in revision):
    sys.exit("Missing source revision")
if info["UIDeviceFamily"] != [1] or not all(info.get(k) for k in (
    "NSMicrophoneUsageDescription", "NSSpeechRecognitionUsageDescription", "NSCameraUsageDescription")):
    sys.exit("Check iPhone targets and privacy declarations")
for target, identifier in [(app,expected),(widget,expected+".widgets")]:
    meta = read(target / "Info.plist")
    if (meta["CFBundleIdentifier"] != identifier or meta["CFBundleVersion"] != number or meta["CantripRevision"] != revision or
        meta["CFBundleShortVersionString"] != info["CFBundleShortVersionString"] or
        meta["CFBundleSupportedPlatforms"] != ["iPhoneOS"]):
        sys.exit("Unexpected identifier, version or platform")
if read(app / "PrivacyInfo.xcprivacy")["NSPrivacyTracking"]:
    sys.exit("Unexpected tracking setting")
print(f"Verified Cantrip {info['CFBundleShortVersionString']} ({number}) and widgets for iPhone")
PY
if [[ $mode == archive ]]; then
    mkdir -p "$dir"
    ditto -c -k --norsrc --noextattr --keepParent "$archive" "$dir/Cantrip.zip"
    (cd "$dir"; shasum -a 256 Cantrip.zip > SHA256SUMS)
elif [[ $mode == upload ]]; then
    [[ "${CANTRIP_TEAM:-}" =~ ^[A-Z0-9]{10}$ ]] || fail 'Missing distribution team'
    [[ "${ASC_KEY_ID:-}" =~ ^[A-Z0-9]{10}$ ]] || fail 'Missing App Store Connect key ID'
    : "${ASC_ISSUER_ID:?Missing issuer}" "${ASC_PRIVATE_KEY:?Missing signing key}"
    key="$scratch/AuthKey_$ASC_KEY_ID.p8"
    printf '%s\n' "$ASC_PRIVATE_KEY" > "$key"
    unset ASC_PRIVATE_KEY
    python3 - "$scratch/export.plist" "$CANTRIP_TEAM" <<'PY'
import plistlib, sys
with open(sys.argv[1], "wb") as out:
    plistlib.dump(dict(method="app-store-connect", destination="upload", signingStyle="automatic",
        teamID=sys.argv[2], testFlightInternalTestingOnly=True, manageAppVersionAndBuildNumber=False), out)
PY
    xcodebuild -exportArchive -archivePath "$archive" -exportOptionsPlist "$scratch/export.plist" \
        -exportPath "$scratch/export" -allowProvisioningUpdates -authenticationKeyPath "$key" \
        -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID"
fi
