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
  cargo build --locked --release \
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
plutil -replace NSCameraUsageDescription -string "Cantrip mirrors and records a cabled iPhone's screen for a capture." "$bundle/Contents/Info.plist"

if xcrun --find actool >/dev/null 2>&1; then
  icon_output="$root/target/AppIcon.assets"
  icon_info="$root/target/AppIcon-info.plist"
  rm -rf "$icon_output"
  mkdir -p "$icon_output"
  xcrun actool "$root/app/AppIcon.icon" \
    --compile "$icon_output" \
    --platform macosx \
    --minimum-deployment-target 15.0 \
    --app-icon AppIcon \
    --standalone-icon-behavior all \
    --output-partial-info-plist "$icon_info" \
    --output-format human-readable-text \
    --warnings \
    --notices >&2
  cp "$icon_output/AppIcon.icns" "$icon_output/Assets.car" "$bundle/Contents/Resources/"
elif [ -f "/Applications/Hex.app/Contents/Resources/AppIcon.icns" ] && [ -f "/Applications/Hex.app/Contents/Resources/Assets.car" ]; then
  echo "actool unavailable (CommandLineTools); reusing AppIcon resources from /Applications/Hex.app" >&2
  cp "/Applications/Hex.app/Contents/Resources/AppIcon.icns" "$bundle/Contents/Resources/"
  cp "/Applications/Hex.app/Contents/Resources/Assets.car" "$bundle/Contents/Resources/"
fi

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
