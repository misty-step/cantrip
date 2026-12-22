#!/usr/bin/env bash
# The trusted release jobs have only .github/release/ checked out. Read the
# version and release notes from the dispatched commit, never a build output.
# shellcheck source=.github/release/lib.sh
. "$(dirname "$0")/lib.sh"

[[ "$GITHUB_REPOSITORY" == misty-step/cantrip && "$GITHUB_REF" == refs/heads/master &&
   "$GITHUB_EVENT_NAME" == workflow_dispatch && "$GITHUB_SHA" =~ ^[0-9a-f]{40}$ ]] ||
  die 'Dispatch the Cantrip desktop workflow from master.'
repo="https://github.com/$GITHUB_REPOSITORY"
api="repos/$GITHUB_REPOSITORY"

read_source() {
  gh api -H 'Accept: application/vnd.github.raw+json' "$api/contents/$1?ref=$GITHUB_SHA"
}

if [[ $1 == plan ]]; then
  VERSION=$(read_source Cargo.toml | python3 -c 'import sys,tomllib; print(tomllib.load(sys.stdin.buffer)["package"]["version"])')
fi
# Cantrip's own numbering continues from v0.1.15. The 3.x tags carried the
# upstream Hex number and stay published; 1.0 needs its own decision.
[[ "$VERSION" =~ ^0\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || die 'Expected a stable 0.Y.Z.'
(( BASH_REMATCH[1] >= 2 )) || die 'Choose a version after the v0.1.15 release.'
tag="v$VERSION"
mac="cantrip-$tag-aarch64-apple-darwin.zip"
linux="cantrip-$tag-x86_64-unknown-linux-gnu.tar.gz"
notes="docs/releases/$VERSION.md"
out="$RUNNER_TEMP/release"

# Allow annotated and lightweight tags. Recheck at publication, after the
# potentially lengthy build and notarization; never move a tag to fit a build.
check_refs() {
  local refs commit
  refs=$(git ls-remote --exit-code "$repo.git" refs/heads/master "refs/tags/$tag" "refs/tags/$tag^{}")
  [[ $(awk '$2 == "refs/heads/master" {print $1}' <<<"$refs") == "$GITHUB_SHA" ]] ||
    die 'master moved since dispatch.'
  commit=$(awk -v ref="refs/tags/$tag" '$2 == ref {sha=$1} $2 == ref"^{}" {peeled=$1}
    END {print peeled ? peeled : sha}' <<<"$refs")
  [[ $commit == "$GITHUB_SHA" ]] || die "$tag must already point to this master commit."
}

new_release() {
  local tags
  tags=$(gh api --paginate "$api/releases?per_page=100" --jq '.[].tag_name')
  if grep -Fxq "$tag" <<<"$tags"; then die "A release or draft already exists for $tag."; fi
}

assemble() {
  mkdir "$out"
  cp "$RUNNER_TEMP/in/package-mac/$mac" "$RUNNER_TEMP/in/package-linux/$linux" "$out/"
  read_source "$notes" > "$out/INSTALL.md"
  test -s "$out/INSTALL.md"
  jq -n --arg version "$VERSION" --arg commit "$GITHUB_SHA" --arg source "$repo" \
    --arg build "$repo/actions/runs/$GITHUB_RUN_ID" --arg mac "$mac" --arg linux "$linux" \
    --arg mac_sha "$(sha256 "$out/$mac" | cut -c1-64)" \
    --arg linux_sha "$(sha256 "$out/$linux" | cut -c1-64)" \
    '{version:$version, commit:$commit, source:$source, build:$build, signature_bundle:"cantrip.sigstore.json",
      packages:{($mac):{sha256:$mac_sha, signing:"Developer ID Application", notarization:"Accepted and stapled"},
                ($linux):{sha256:$linux_sha, signing:"GitHub artifact attestation"}}}' > "$out/provenance.json"
  local digest
  digest=$(bash .github/release/write-checksums.sh "$out")
  echo "digest=$digest" >> "$GITHUB_OUTPUT"
}

verify() (
  cd "$1"
  # Check the job output before trusting filenames in the manifest. Recompute
  # the entire list so an omitted asset cannot pass a partial checksum check.
  [[ "$MANIFEST" =~ ^[a-f0-9]{64}$ && "$(sha256 SHA256SUMS | cut -c1-64)" == "$MANIFEST" ]] ||
    die 'Unexpected SHA256SUMS digest.'
  local files=(INSTALL.md "$mac" "$linux" provenance.json SHA256SUMS cantrip.sigstore.json)
  [[ $(find . -mindepth 1 -maxdepth 1 | wc -l) -eq ${#files[@]} ]] || die 'Unexpected release contents.'
  for file in "${files[@]}"; do
    [[ -s "$file" && -f "$file" && ! -L "$file" ]] || die "Missing or invalid $file."
  done
  sha256 INSTALL.md "$mac" "$linux" provenance.json | cmp - SHA256SUMS
  sha256 -c SHA256SUMS
  for file in SHA256SUMS INSTALL.md "$mac" "$linux" provenance.json; do
    gh attestation verify "$file" --bundle cantrip.sigstore.json -R "$GITHUB_REPOSITORY" \
      --signer-workflow "$GITHUB_REPOSITORY/.github/workflows/release.yml" \
      --source-ref refs/heads/master --source-digest "$GITHUB_SHA" --deny-self-hosted-runners
  done

  # On a fresh Mac, check the exact ZIP (including the release download for
  # publish). Nothing from either package is executed in a trusted job.
  local scratch app plist
  scratch=$(mktemp -d)
  ditto -x -k "$mac" "$scratch"
  app="$scratch/Cantrip.app"
  plist="$app/Contents/Info.plist"
  test "$(plutil -extract CFBundleIdentifier raw "$plist")" = io.mistystep.cantrip
  test "$(plutil -extract CFBundleExecutable raw "$plist")" = Cantrip
  test "$(plutil -extract CFBundleShortVersionString raw "$plist")" = "$VERSION"
  codesign --verify --deep --strict "$app"
  codesign -dv --verbose=4 "$app" 2>&1 | grep '^Authority=Developer ID Application:' >/dev/null
  xcrun stapler validate "$app"
  spctl --assess --type execute "$app"
)

publish() {
  verify "$out"
  check_refs
  new_release
  gh release create "$tag" -R "$GITHUB_REPOSITORY" --verify-tag --draft --title "Cantrip $tag" \
    --notes-file "$out/INSTALL.md" "$out/"*
  local id draft download
  id=$(gh release view "$tag" -R "$GITHUB_REPOSITORY" --json databaseId,isDraft --jq 'select(.isDraft) | .databaseId')
  [[ $id =~ ^[0-9]+$ ]] || die 'Expected a new draft.'
  download=$(mktemp -d)
  gh release download "$tag" -R "$GITHUB_REPOSITORY" --dir "$download"
  verify "$download"
  check_refs
  # Fail closed if assets or release state changed during review. A failed
  # upload stays a draft for manual inspection; reruns never update it.
  draft=$(gh api "$api/releases/$id")
  jq -e --arg tag "$tag" '.draft and .tag_name == $tag and (.assets | length == 6)' <<<"$draft" >/dev/null
  for file in "$download/"*; do
    expected=$(jq -er --arg name "${file##*/}" '.assets[] | select(.name==$name and .state=="uploaded") | .digest' <<<"$draft")
    test "$expected" = "sha256:$(sha256 "$file" | cut -c1-64)"
  done
  gh api --method PATCH "$api/releases/$id" -F draft=false -f make_latest=true --jq '.html_url'
}

case "$1" in
  plan)
    check_refs
    new_release
    [[ -n $(read_source "$notes") ]] || die "Add release notes at $notes."
    echo "version=$VERSION" >> "$GITHUB_OUTPUT"
    ;;
  assemble) assemble ;;
  verify) verify "$out" ;;
  publish) publish ;;
  *) die 'Expected plan, assemble, verify or publish.' ;;
esac
