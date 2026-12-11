#!/usr/bin/env bash
set -euo pipefail

# Builds, signs, and installs Cantrip.app into /Applications/Cantrip.app and links
# ~/.local/bin/cantrip without modifying stock /Applications/Hex.app.

no_open=0
for arg in "$@"; do
  case "$arg" in
    --no-open) no_open=1 ;;
    *)
      echo "Usage: $0 [--no-open]" >&2
      exit 1
      ;;
  esac
done

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
# shellcheck source=scripts/macos-signing.sh
. "$root/scripts/macos-signing.sh"

export MACOSX_DEPLOYMENT_TARGET=15.0
export CANTRIP_BUILD=1
export HEX_LOCAL_BUILD=1
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
commit_sha=$(git -C "$root" rev-parse --short=7 HEAD 2>/dev/null || echo "dev")

identity=${CANTRIP_CODESIGN_IDENTITY:-}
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
executable_name="hex"

bundle="$root/target/app/$app_name.app"
executable="$bundle/Contents/MacOS/$executable_name"

sign() {
  if [ "$identity" = - ]; then
    codesign --force --sign - "$@"
  else
    codesign --force --timestamp --options runtime --sign "$identity" "$@"
  fi
}

SCRAWL_HELPER_PLIST="$root/packaging/macos/scrawl-helper-Info.plist" \
  nice -n 15 cargo build --locked --release \
    --config "env.CANTRIP_BUILD='1'" \
    --config "env.HEX_LOCAL_BUILD='1'" \
    --config "env.HEX_COMMIT='$commit_sha'" \
    --manifest-path "$root/Cargo.toml" >&2

rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$bundle/Contents/Library"
cp "$root/target/release/hex" "$executable"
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
plutil -replace NSMicrophoneUsageDescription -string "Cantrip uses your microphone for voice dictation." "$bundle/Contents/Info.plist"
plutil -replace NSAccessibilityUsageDescription -string "Cantrip uses Accessibility to listen for your dictation shortcut and paste dictation into the active app." "$bundle/Contents/Info.plist"
plutil -replace NSAppleEventsUsageDescription -string "Cantrip uses automation to identify the foreground app and pause supported media while you dictate." "$bundle/Contents/Info.plist"
plutil -replace NSAudioCaptureUsageDescription -string "Cantrip records the other participants' audio only while you record a meeting, and keeps it on this Mac." "$bundle/Contents/Info.plist"
plutil -replace NSCalendarsUsageDescription -string "Cantrip reads your calendar on this Mac to remind you before meetings and title their recordings." "$bundle/Contents/Info.plist"
plutil -replace NSCalendarsFullAccessUsageDescription -string "Cantrip reads your calendar on this Mac to remind you before meetings and title their recordings." "$bundle/Contents/Info.plist"
plutil -replace NSCameraUsageDescription -string "Cantrip mirrors and records a cabled iPhone's screen for a capture." "$bundle/Contents/Info.plist"

if [ ! -f "$root/assets/icons/cantrip-app.icns" ]; then
  python3 "$root/scripts/generate-cantrip-icons.py" >&2
fi
cp "$root/assets/icons/cantrip-app.icns" "$bundle/Contents/Resources/AppIcon.icns"

sign "$bundle/Contents/Library/HexMicrophone.driver"
sign --identifier "$bundle_id.scrawl-helper" "$bundle/Contents/MacOS/scrawl-helper"
sign --entitlements "$root/.github/release/hex.entitlements" "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle" >&2

install_dir="/Applications"
installed_bundle="$install_dir/$app_name.app"
staged_bundle="$install_dir/.$app_name.app.installing"

if [ -e "$installed_bundle" ] || [ -L "$installed_bundle" ]; then
  existing_id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$installed_bundle/Contents/Info.plist" 2>/dev/null || true)
  if [ "$existing_id" != "$bundle_id" ]; then
    echo "Refusing to replace $installed_bundle (bundle id: $existing_id != $bundle_id)" >&2
    exit 1
  fi
fi

# Stop any previously running Cantrip.app ONLY (never touch /Applications/Hex.app).
installed_exec="$installed_bundle/Contents/MacOS/$executable_name"
if LC_ALL=C pgrep -f "$installed_exec" >/dev/null 2>&1; then
  LC_ALL=C pkill -TERM -f "$installed_exec" || true
  attempts=30
  while LC_ALL=C pgrep -f "$installed_exec" >/dev/null 2>&1; do
    if [ "$attempts" -eq 0 ]; then
      echo "Timed out waiting for $installed_exec to stop." >&2
      exit 1
    fi
    attempts=$((attempts - 1))
    sleep 1
  done
fi

rm -rf "$staged_bundle"
/usr/bin/ditto "$bundle" "$staged_bundle"
rm -rf "$installed_bundle"
mv "$staged_bundle" "$installed_bundle"

mkdir -p "$HOME/.local/bin"
ln -sf "$installed_bundle/Contents/MacOS/$executable_name" "$HOME/.local/bin/cantrip"

if [ "$no_open" -eq 0 ]; then
  /usr/bin/open "$installed_bundle"
fi

echo "$installed_bundle"
