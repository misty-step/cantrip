#!/usr/bin/env bash
# Offline trust-boundary checks. No signatures, network or signing credentials.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GITHUB_REPOSITORY=misty-step/cantrip GITHUB_REF=refs/heads/master GITHUB_EVENT_NAME=workflow_dispatch
export RUNNER_TEMP="$work" GITHUB_OUTPUT="$work/output" GITHUB_RUN_ID=1
GITHUB_SHA=$(git rev-parse HEAD)
VERSION=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
export GITHUB_SHA VERSION
export HEAD_SHA="$GITHUB_SHA" TAG_SHA="$GITHUB_SHA" EXISTING=''
cat > "$work/git" <<'GIT'
#!/usr/bin/env bash
[[ $1 == ls-remote ]] || exit 99
echo "$HEAD_SHA refs/heads/master"
echo "$TAG_SHA refs/tags/v$VERSION"
GIT
cat > "$work/gh" <<'GH'
#!/usr/bin/env bash
case "$*" in
  api*contents/Cargo.toml*) cat Cargo.toml ;;
  api*contents/docs/releases/*) cat "docs/releases/$VERSION.md" ;;
  api*releases?per_page=100*) echo "$EXISTING" ;;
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
run plan
grep -Fx "version=$VERSION" "$GITHUB_OUTPUT"
GITHUB_REF=refs/heads/other refuse plan "from master"
HEAD_SHA=changed refuse plan "master moved"
TAG_SHA=changed refuse plan "must already point"
EXISTING="v$VERSION" refuse plan "already exists"
if env -u CANTRIP_DEVELOPER_ID_P12 bash .github/release/cantrip-sign-mac.sh >"$work/log" 2>&1; then exit 1; fi
grep -Fq "Missing certificate" "$work/log"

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
echo 'Release planning, missing identity and artifact substitution checks passed.'
