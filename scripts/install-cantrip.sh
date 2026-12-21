#!/usr/bin/env bash
set -euo pipefail

# Builds, signs, and installs Cantrip.app into /Applications/Cantrip.app and links
# ~/.local/bin/cantrip without modifying stock /Applications/Hex.app.
# --build-only stops after signature verification in target/app.

no_open=0
build_only=0
stage_release=0
for arg in "$@"; do
  case "$arg" in
    --no-open) no_open=1 ;;
    --build-only) build_only=1 ;;
    --stage-release) build_only=1; stage_release=1 ;;
    *)
      echo "Usage: $0 [--build-only | --stage-release] [--no-open]" >&2
      exit 1
      ;;
  esac
done

root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
# shellcheck source=scripts/macos-signing.sh
. "$root/scripts/macos-signing.sh"

export MACOSX_DEPLOYMENT_TARGET=15.0
export CANTRIP_BUILD=1
export HEX_LOCAL_BUILD=1
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
commit_sha=$(git -C "$root" rev-parse --short=7 HEAD 2>/dev/null || echo "dev")

identity=${CANTRIP_CODESIGN_IDENTITY:-}
if [ "$stage_release" -eq 1 ]; then
  # The credential-free build can only stage a stable bundle. This temporary
  # signature is replaced in the isolated Developer ID job before distribution.
  export HEX_LOCAL_BUILD=0 HEX_BUILD_CHANNEL=stable
  unset HEX_TEST_BUILD
  identity=-
fi
if [ -z "$identity" ]; then
  identity=$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Developer ID Application:.*\)"/\1/p' | head -1 || true)
fi
team_id=
if [ -n "$identity" ]; then
  team_id=$(printf '%s' "$identity" | sed -n 's/.*(\([A-Z0-9]*\))$/\1/p')
  echo "Signing Cantrip.app with: $identity" >&2
else
  identity=-
  echo "No Developer ID Application identity found; using ad-hoc signing (-)" >&2
fi

version=$(hex_version "$root")
build_number=$(hex_build_number "$version")
app_name="Cantrip"
bundle_id="io.mistystep.cantrip"
executable_name="$app_name"

bundle="$root/target/app/$app_name.app"
executable="$bundle/Contents/MacOS/$executable_name"

sign() {
  if [ "$identity" = - ]; then
    codesign --force --sign - "$@"
  else
    codesign --force --timestamp --options runtime --sign "$identity" "$@"
  fi
}

# The menu templates are compiled into the executable. Refresh before Cargo.
for icon in cantrip-app.icns cantrip-currents.png cantrip-menubar-{idle,recording}@2x.png; do
  if [[ ! -f "$root/assets/icons/$icon" || "$root/site/cantrip/mark.svg" -nt "$root/assets/icons/$icon" ||
        "$root/scripts/generate-cantrip-icons.swift" -nt "$root/assets/icons/$icon" ]]; then
    swift "$root/scripts/generate-cantrip-icons.swift" --mac-only >&2
    break
  fi
done

SCRAWL_HELPER_PLIST="$root/packaging/macos/scrawl-helper-Info.plist" \
  nice -n 15 cargo build --locked --release --bin cantrip \
    --config "env.CANTRIP_BUILD='1'" \
    --config "env.HEX_LOCAL_BUILD='$HEX_LOCAL_BUILD'" \
    --config "env.HEX_COMMIT='$commit_sha'" \
    --manifest-path "$root/Cargo.toml" >&2

rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$bundle/Contents/Library"
cp "$root/target/release/cantrip" "$executable"
cp "$root/target/release/scrawl-helper" "$bundle/Contents/MacOS/scrawl-helper"
cp "$root/app/Info.plist" "$bundle/Contents/Info.plist"
cp "$root/LICENSE" "$root/THIRD_PARTY_NOTICES.md" "$bundle/Contents/Resources/"

HEX_VERSION="$version" \
HEX_BUILD_NUMBER="$build_number" \
HEX_TEAM_ID="$team_id" \
HEX_CODESIGN_IDENTITY="${identity#-}" \
HEX_SKIP_INSTALL_SCRIPT=1 \
  "$root/scripts/build-hex-microphone-driver.sh" "$bundle/Contents/Library" >&2

/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $build_number" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $bundle_id" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleExecutable $executable_name" "$bundle/Contents/Info.plist"
plutil -replace CFBundleName -string "$app_name" "$bundle/Contents/Info.plist"
plutil -replace CFBundleDisplayName -string "$app_name" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleURLTypes:0:CFBundleURLName $bundle_id" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleURLTypes:0:CFBundleURLSchemes:0 cantrip" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :UTExportedTypeDeclarations:0:UTTypeDescription Cantrip Annotation" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Delete :CFBundleIconName" "$bundle/Contents/Info.plist" 2>/dev/null || true
plutil -replace CFBundleIconFile -string "AppIcon" "$bundle/Contents/Info.plist"
plutil -replace NSMicrophoneUsageDescription -string "Cantrip records your dictation, saves it locally, and sends audio to your selected provider when cloud recognition is enabled." "$bundle/Contents/Info.plist"
plutil -replace NSAccessibilityUsageDescription -string "Cantrip uses Accessibility to listen for your dictation shortcut and paste dictation into the active app." "$bundle/Contents/Info.plist"
plutil -replace NSAppleEventsUsageDescription -string "Cantrip uses automation to identify the foreground app and pause supported media while you dictate." "$bundle/Contents/Info.plist"
plutil -replace NSAudioCaptureUsageDescription -string "Cantrip records the other participants' audio only while you record a meeting, and keeps it on this Mac." "$bundle/Contents/Info.plist"
plutil -replace NSCalendarsUsageDescription -string "Cantrip reads your calendar on this Mac to remind you before meetings and title their recordings." "$bundle/Contents/Info.plist"
plutil -replace NSCalendarsFullAccessUsageDescription -string "Cantrip reads your calendar on this Mac to remind you before meetings and title their recordings." "$bundle/Contents/Info.plist"
plutil -replace NSCameraUsageDescription -string "Cantrip mirrors and records a cabled iPhone's screen for a capture." "$bundle/Contents/Info.plist"

cp "$root/assets/icons/cantrip-app.icns" "$bundle/Contents/Resources/AppIcon.icns"

sign "$bundle/Contents/Library/HexMicrophone.driver"
sign --identifier "$bundle_id.scrawl-helper" "$bundle/Contents/MacOS/scrawl-helper"
sign --entitlements "$root/.github/release/hex.entitlements" "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle" >&2

if [ "$build_only" -eq 1 ]; then
  echo "$bundle"
  exit 0
fi

if [ "$no_open" -eq 1 ]; then
  exec python3 "$root/scripts/activate-cantrip.py" --no-open
fi
exec python3 "$root/scripts/activate-cantrip.py"
