#!/usr/bin/env bash
# Offline trust-boundary checks. No signatures, network or signing credentials.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GITHUB_REPOSITORY=misty-step/cantrip GITHUB_REF=refs/heads/master GITHUB_EVENT_NAME=workflow_dispatch
export TMPDIR="$work" RUNNER_TEMP="$work" GITHUB_OUTPUT="$work/output" GITHUB_RUN_ID=1
GITHUB_SHA=$(git rev-parse HEAD)
VERSION=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
export GITHUB_SHA VERSION BASE_TAG="$VERSION"
export HEAD_SHA="$GITHUB_SHA" TAG_SHA="$GITHUB_SHA" EXISTING=''
cat > "$work/git" <<'GIT'
#!/usr/bin/env bash
[[ $1 == ls-remote ]] || exit 99
echo "$HEAD_SHA refs/heads/master"
if [[ -f $RUNNER_TEMP/created ]]; then
  echo "$GITHUB_SHA refs/tags/v$VERSION"
elif [[ -n $TAG_SHA ]]; then
  echo "$TAG_SHA refs/tags/v$BASE_TAG"
  if [[ -n ${PEELED:-} ]]; then echo "$PEELED refs/tags/v$VERSION^{}"; fi
fi
echo "older refs/tags/v0.1.15"
if [[ -n ${NEWER:-} ]]; then echo "later refs/tags/$NEWER"; fi
GIT
cat > "$work/gh" <<'GH'
#!/usr/bin/env bash
set -eu
case "$*" in
  api*contents/Cargo.toml*ref="${BEFORE:-unused}") printf '[package]\nversion = "%s"\n' "$PREVIOUS" ;;
  api*contents/Cargo.toml*) if [[ -n ${PLANNED:-} ]]; then printf '[package]\nversion = "%s"\n' "$PLANNED"; else cat Cargo.toml; fi ;;
  api*contents/docs/releases/*) cat "docs/releases/$VERSION.md" ;;
  api*releases?per_page=100*) echo "$EXISTING" ;;
  "attestation verify "*)
    [[ $* == *"--source-ref refs/heads/master --source-digest $GITHUB_SHA --deny-self-hosted-runners" ]]
    echo "$3" >> "$RUNNER_TEMP/verified"
    ;;
  "api --method POST "*"/git/refs -f ref=refs/tags/v$VERSION -f sha=$GITHUB_SHA")
    touch "$RUNNER_TEMP/created" ;;
  "release create v$VERSION "*" --verify-tag --draft "*)
    mkdir "$RUNNER_TEMP/draft"
    while [[ $1 != --notes-file ]]; do shift; done
    shift 2
    [[ $# == 6 ]]
    cp "$@" "$RUNNER_TEMP/draft/" ;;
  "release view v$VERSION "*) echo 42 ;;
  "release download v$VERSION "*)
    cp "$RUNNER_TEMP/draft/"* "${!#}/"
    if [[ ${FAULT:-} == missing ]]; then rm "${!#}/"*.zip; fi ;;
  "api repos/$GITHUB_REPOSITORY/releases/42"|"api --method PATCH repos/$GITHUB_REPOSITORY/releases/42 -F draft=false -f make_latest=true")
    draft=true
    if [[ $2 == --method ]]; then
      touch "$RUNNER_TEMP/published"
      draft=false
    fi
    cd "$RUNNER_TEMP/draft"
    shasum -a 256 * | jq -Rn --arg tag "v$VERSION" --arg fault "${FAULT:-}" --argjson draft "$draft" '
      {draft:$draft, prerelease:false, tag_name:$tag, html_url:"fixture", assets:[inputs | split("  ") |
        {name:.[1], state:"uploaded", digest:("sha256:"+.[0])}]}
      | if $fault=="empty" then .assets=[] elif $fault=="tampered" then .assets[0].digest="changed" else . end' ;;
  *) echo 'Unexpected call' >&2; exit 99 ;;
esac
GH
chmod +x "$work/git" "$work/gh"
export PATH="$work:$PATH"
run() { bash .github/release/cantrip-release.sh "$1"; }
refuse() {
  if run "$1" >"$work/log" 2>&1 || ! grep -Fq "$2" "$work/log"; then
    cat "$work/log" >&2
    echo "Expected rejection: $2" >&2
    exit 1
  fi
}
bad_version() { PLANNED=$1 refuse plan "$2"; }
run plan
grep -Fx "version=$VERSION" "$GITHUB_OUTPUT"
# Mac launch services should prefer the new bundle even across the v0 reset.
# shellcheck source=scripts/macos-signing.sh
. scripts/macos-signing.sh
unset HEX_BUILD_NUMBER
test "$(hex_build_number "$VERSION")" -gt "$(hex_build_number 3.8.2)"
test "$(hex_build_number "$VERSION")" -gt "$(hex_build_number 3.12.4)"

# An ordinary master push advances the last shipped patch; a reviewed
# version bump can still start a new series without a tag.
export BEFORE=0000000000000000000000000000000000000001 PREVIOUS=0.1.15
: > "$GITHUB_OUTPUT"
GITHUB_EVENT_NAME=push PREVIOUS="$VERSION" TAG_SHA=older run plan
grep -Fx "version=${VERSION%.*}.$((${VERSION##*.}+1))" "$GITHUB_OUTPUT"
GITHUB_EVENT_NAME=push PREVIOUS="$VERSION" TAG_SHA=older BASE_TAG="${VERSION%.*}.99" run plan
grep -Fx "version=${VERSION%.*}.100" "$GITHUB_OUTPUT"
GITHUB_EVENT_NAME=push TAG_SHA='' run plan
grep -Fx "version=$VERSION" "$GITHUB_OUTPUT"
test ! -e "$work/created"
GITHUB_EVENT_NAME=push PREVIOUS=0.99.0 refuse plan "must increase"
TAG_SHA=annotated PEELED="$GITHUB_SHA" run plan
NEWER=v0.99.0 run plan
grep -Fx "version=0.99.1" "$GITHUB_OUTPUT"
GITHUB_EVENT_NAME=release refuse plan "from master"
GITHUB_REF=refs/tags/v"$VERSION" refuse plan "from master"
GITHUB_REF=refs/heads/other refuse plan "from master"
HEAD_SHA=changed refuse plan "master moved"
TAG_SHA=changed run plan
grep -Fx "version=${VERSION%.*}.$((${VERSION##*.}+1))" "$GITHUB_OUTPUT"
EXISTING="v$VERSION" refuse plan "already exists"
# Never return to the upstream number, repeat an old Cantrip one or ship a prerelease.
for bad in 3.12.5 1.0.0 0.2 0.2.0-beta.1 00.2.0 0.02.0; do bad_version "$bad" "stable 0.Y.Z"; done
bad_version 0.1.16 "after the v0.1.15"
if env -u CANTRIP_DEVELOPER_ID_P12 bash .github/release/cantrip-sign-mac.sh >"$work/log" 2>&1; then exit 1; fi
grep -Fq "Missing certificate" "$work/log"

# Identity diagnostics report counts and never repeat the keychain listing.
cat > "$work/identities" <<'IDENTITIES'

Policy: Code Signing
  Matching identities
  1) 0123456789012345678901234567890123456789 "Developer ID Application: Synthetic Person (AAAAAAAAAA)" (CSSMERR_TP_NOT_TRUSTED)
  2) 9876543210987654321098765432109876543210 "Apple Development: Synthetic Person (BBBBBBBBBB)" (CSSMERR_TP_CERT_EXPIRED)
     2 identities found

  Valid identities only
     0 valid identities found
IDENTITIES
awk -v team=AAAAAAAAAA -v policy=codesigning -f .github/release/identity-diagnostics.awk \
  "$work/identities" >"$work/log"
diff - "$work/log" <<'EXPECTED'
Identity diagnostics (codesigning): total=2 valid=0 unflagged=0 expired=1 revoked=0 untrusted=1 other_error=0
Identity diagnostics (codesigning): developer_id_application=1 apple_development=1 apple_distribution=0 other_type=0 team_match=1 developer_id_and_team=1
EXPECTED

# The transport must reject a replaced package even with a new checksum list.
dir="$work/in/package-linux"
mkdir -p "$dir"
echo initial > "$dir/file"
digest=$(bash .github/release/write-checksums.sh "$dir")
export HEX_DIGESTS="package-linux=$digest"
check() { bash .github/release/verify-artifacts.sh "$work/in"; }
check
echo changed > "$dir/file"
if check >"$work/log" 2>&1; then exit 1; fi
grep -Fq "Checksum mismatch" "$work/log"
bash .github/release/write-checksums.sh "$dir" >/dev/null
if check >"$work/log" 2>&1; then exit 1; fi
grep -Fq "reported digest" "$work/log"

# Exercise the real assembly, checksum, draft download and publication logic.
# Only the network, Git refs and macOS verification tools are simulated here.
cat > "$work/apple" <<'APPLE'
#!/usr/bin/env bash
case "${0##*/}:$*" in
  plutil:*CFBundleIdentifier*) echo io.mistystep.cantrip ;;
  plutil:*CFBundleExecutable*) echo Cantrip ;;
  plutil:*CFBundleShortVersionString*) echo "$VERSION" ;;
  codesign:-dv*) echo "Authority=Developer ID Application: Fixture" ;;
  codesign:--verify*|ditto:*|xcrun:stapler*|spctl:--assess*) ;;
  *) exit 99 ;;
esac
APPLE
chmod +x "$work/apple"
for command in plutil codesign ditto xcrun spctl; do ln -s apple "$work/$command"; done
mkdir -p "$work/in/package-mac"
echo mac > "$work/in/package-mac/cantrip-v$VERSION-aarch64-apple-darwin.zip"
echo linux > "$dir/cantrip-v$VERSION-x86_64-unknown-linux-gnu.tar.gz"
run assemble
MANIFEST=$(sed -n 's/^digest=//p' "$GITHUB_OUTPUT")
export MANIFEST
echo bundle > "$work/release/cantrip.sigstore.json"
NEWER=v0.99.0 refuse publish "newer v0 tag"
TAG_SHA=changed refuse publish "must already point"
for fault in missing empty tampered; do
  if FAULT="$fault" run publish > "$work/log" 2>&1 || [[ -e $work/published || ! -d $work/draft ]]; then
    cat "$work/log" >&2
    echo "Expected $fault draft to stay private" >&2
    exit 1
  fi
  mv "$work/draft" "$work/$fault"
done
: > "$work/verified"
TAG_SHA='' GITHUB_EVENT_NAME=push run publish
test -e "$work/created"
test -e "$work/published"
test "$(wc -l < "$work/verified")" -eq 10
echo 'Release planning, identity, transport and draft publication checks passed.'
