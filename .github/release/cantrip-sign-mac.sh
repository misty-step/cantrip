#!/usr/bin/env bash
# --preflight checks only the protected signing identity on a fresh runner.
# Signing additionally requires verified mac-input and notarization credentials.
# shellcheck source=.github/release/lib.sh
. "$(dirname "$0")/lib.sh"
umask 077

: "${CANTRIP_DEVELOPER_ID_P12:?Missing certificate}" "${CANTRIP_DEVELOPER_ID_PASSWORD:?Missing certificate password}"
[[ "${CANTRIP_TEAM:-}" =~ ^[A-Z0-9]{10}$ ]] || die 'Missing or invalid team.'
if [[ ${1:-} != --preflight ]]; then
  : "${ASC_PRIVATE_KEY:?Missing notary key}" "${ASC_ISSUER_ID:?Missing notary issuer}"
  [[ "${ASC_KEY_ID:-}" =~ ^[A-Z0-9]{10}$ ]] || die 'Missing or invalid key ID.'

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
fi

scratch=$(mktemp -d)
keychain="$scratch/signing.keychain-db"
cleanup() {
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -rf "$scratch"
}
trap cleanup EXIT
# Apple's public Developer ID G2 intermediate. A fresh runner lacks it, and
# without it a G2 certificate has no chain to Apple's root, so it is not a
# valid identity. The digest is Apple's published SHA-256 fingerprint.
intermediate="$scratch/DeveloperIDG2CA.cer"
curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
  --retry 3 --output "$intermediate" https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer
[[ $(sha256 "$intermediate" | cut -c1-64) == f16cd3c54c7f83cea4bf1a3e6a0819c8aaa8e4a1528fd144715f350643d2df3a ]] ||
  die 'Unexpected Developer ID G2 intermediate certificate.'
password=$(uuidgen)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$CANTRIP_DEVELOPER_ID_P12" | base64 -D > "$scratch/identity.p12"
security import "$scratch/identity.p12" -k "$keychain" -f pkcs12 -P "$CANTRIP_DEVELOPER_ID_PASSWORD" \
  -T /usr/bin/codesign -T /usr/bin/security >/dev/null
# An export can already carry the intermediate, and importing it twice fails.
# (grep reads all input: quitting early would break the pipe under pipefail.)
if security find-certificate -a -Z "$keychain" |
  grep -Fi 'SHA-256 hash: F16CD3C54C7F83CEA4BF1A3E6A0819C8AAA8E4A1528FD144715F350643D2DF3A' >/dev/null; then
  echo 'The certificate export already includes the Developer ID G2 intermediate.'
else
  security import "$intermediate" -k "$keychain" >/dev/null
fi
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
unset CANTRIP_DEVELOPER_ID_P12 CANTRIP_DEVELOPER_ID_PASSWORD password
rm "$scratch/identity.p12"
# Trust evaluation and codesign find the intermediate through the search list.
# Keep the existing keychains; deleting ours in cleanup removes it again.
search=()
while IFS= read -r entry; do
  entry=${entry#*\"}
  [[ -z $entry ]] || search+=("${entry%\"*}")
done < <(security list-keychains -d user)
security list-keychains -d user -s "$keychain" ${search[@]+"${search[@]}"}
identity=$(security find-identity -v -p codesigning "$keychain" |
  awk -v team="$CANTRIP_TEAM" '/"Developer ID Application:/ && index($0, "("team")\"") { print $2 }')
if [[ ! $identity =~ ^[A-Fa-f0-9]{40}$ ]]; then
  # Counts only: never print names, hashes, certificates or key material.
  for policy in codesigning basic; do
    security find-identity -p "$policy" "$keychain" |
      awk -v team="$CANTRIP_TEAM" -v policy="$policy" -f .github/release/identity-diagnostics.awk >&2 || true
  done
  die 'Expected one valid Developer ID Application identity for CANTRIP_TEAM. Check the approved team and certificate in cantrip-release.'
fi
if [[ ${1:-} == --preflight ]]; then
  echo 'One valid Developer ID Application identity matches the approved team.'
  exit 0
fi
printf '%s\n' "$ASC_PRIVATE_KEY" > "$scratch/AuthKey.p8"
unset ASC_PRIVATE_KEY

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
