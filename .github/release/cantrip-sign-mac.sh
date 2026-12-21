#!/usr/bin/env bash
# Run only after the mac-input SHA256SUMS and its job digest have been checked.
# shellcheck source=.github/release/lib.sh
. "$(dirname "$0")/lib.sh"
umask 077

: "${CANTRIP_DEVELOPER_ID_P12:?Missing certificate}" "${CANTRIP_DEVELOPER_ID_PASSWORD:?Missing certificate password}"
: "${ASC_PRIVATE_KEY:?Missing notary key}" "${ASC_ISSUER_ID:?Missing notary issuer}"
[[ "${CANTRIP_TEAM:-}" =~ ^[A-Z0-9]{10}$ && "${ASC_KEY_ID:-}" =~ ^[A-Z0-9]{10}$ ]] ||
  die 'Missing or invalid team or key ID.'

app="$RUNNER_TEMP/in/mac-input/Cantrip.app"
contents="$app/Contents"
driver="$contents/Library/HexMicrophone.driver"
helper="$contents/MacOS/scrawl-helper"
main="$contents/MacOS/Cantrip"
mic="$driver/Contents/MacOS/HexMicrophoneDriver"
# Actions artifacts store files without execute permissions. Restore only
# these three, rejecting unexpected code, links or resource files.
files=("$main" "$helper" "$mic" "$contents/Info.plist" "$driver/Contents/Info.plist"
       "$contents/_CodeSignature/CodeResources" "$driver/Contents/_CodeSignature/CodeResources"
       "$contents/Resources/AppIcon.icns" "$contents/Resources/LICENSE" "$contents/Resources/THIRD_PARTY_NOTICES.md")
[[ -d "$app" && ! -L "$app" && $(find "$app" ! -type d | wc -l) -eq ${#files[@]} ]] ||
  die 'Unexpected bundle contents.'
for file in "${files[@]}"; do
  [[ -f "$file" && ! -L "$file" && -s "$file" ]] || die 'Invalid bundle file.'
done
test "$(plutil -extract CFBundleIdentifier raw "$contents/Info.plist")" = io.mistystep.cantrip
test "$(plutil -extract CFBundleShortVersionString raw "$contents/Info.plist")" = "$VERSION"
test "$(plutil -extract CFBundleExecutable raw "$contents/Info.plist")" = Cantrip
test "$(plutil -extract CFBundleExecutable raw "$driver/Contents/Info.plist")" = HexMicrophoneDriver
for binary in "$main" "$helper" "$mic"; do
  lipo "$binary" -verify_arch arm64
  chmod 755 "$binary"
done
codesign --verify --deep --strict "$app"

scratch=$(mktemp -d)
keychain="$scratch/signing.keychain-db"
cleanup() {
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -rf "$scratch"
}
trap cleanup EXIT
password=$(uuidgen)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$CANTRIP_DEVELOPER_ID_P12" | base64 -D > "$scratch/identity.p12"
security import "$scratch/identity.p12" -k "$keychain" -f pkcs12 -P "$CANTRIP_DEVELOPER_ID_PASSWORD" \
  -T /usr/bin/codesign -T /usr/bin/security >/dev/null
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
printf '%s\n' "$ASC_PRIVATE_KEY" > "$scratch/AuthKey.p8"
unset CANTRIP_DEVELOPER_ID_P12 CANTRIP_DEVELOPER_ID_PASSWORD ASC_PRIVATE_KEY password
rm "$scratch/identity.p12"
identity=$(security find-identity -v -p codesigning "$keychain" |
  awk -v team="$CANTRIP_TEAM" '/"Developer ID Application:/ && index($0, "("team")\"") { print $2 }')
[[ $identity =~ ^[A-Fa-f0-9]{40}$ ]] || die 'Expected exactly one matching Developer ID Application identity.'

sign() {
  codesign --force --timestamp --options runtime --keychain "$keychain" --sign "$identity" "$@"
}
sign "$driver"
sign --identifier io.mistystep.cantrip.scrawl-helper "$helper"
sign --entitlements .github/release/hex.entitlements "$app"
codesign --verify --deep --strict "$app"
for target in "$app" "$driver" "$helper"; do
  codesign -dv --verbose=4 "$target" 2>&1 | grep -Fx "TeamIdentifier=$CANTRIP_TEAM" >/dev/null
done

ditto -c -k --sequesterRsrc --keepParent "$app" "$scratch/notarize.zip"
xcrun notarytool submit "$scratch/notarize.zip" --key "$scratch/AuthKey.p8" \
  --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" --wait --timeout 45m --output-format json |
  jq -e '.status == "Accepted"' >/dev/null
xcrun stapler staple "$app"
xcrun stapler validate "$app"
mkdir "$RUNNER_TEMP/package"
ditto -c -k --sequesterRsrc --keepParent "$app" "$RUNNER_TEMP/package/cantrip-v$VERSION-aarch64-apple-darwin.zip"
