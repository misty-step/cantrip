#!/usr/bin/env bash
# Run from a clean checkout at the released master commit. Only edits local links.
# --preview skips the published files, to inspect the promoted pages beforehand.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=misty-step/cantrip
tag=v$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
sha=$(git rev-parse HEAD)
if [[ ${1:-} != --preview ]]; then
  # Automatic patch versions are stamped during the build, not committed.
  tag=$(git describe --tags --exact-match --match 'v0.*' "$sha")
  [[ "$tag" =~ ^v0\.[0-9]+\.[0-9]+$ ]]
  git diff --quiet HEAD -- README.md site/cantrip/releases.html
  gh release view "$tag" -R "$repo" --json isDraft,isPrerelease,tagName |
    jq -e --arg tag "$tag" '.tagName == $tag and (.isDraft or .isPrerelease | not)'
  test "$(git rev-parse "$tag^{commit}")" = "$sha"
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  (
    cd "$work"
    mac=cantrip-$tag-aarch64-apple-darwin.zip
    linux=cantrip-$tag-x86_64-unknown-linux-gnu.tar.gz
    files=(INSTALL.md "$mac" "$linux" provenance.json)
    for file in "${files[@]}" SHA256SUMS cantrip.sigstore.json; do
      curl -fsSL "https://github.com/$repo/releases/download/$tag/$file" -o "$file"
    done
    for file in SHA256SUMS "${files[@]}"; do
      gh attestation verify "$file" --bundle cantrip.sigstore.json -R "$repo" \
        --signer-workflow "$repo/.github/workflows/release.yml" \
        --source-ref refs/heads/master --source-digest "$sha" --deny-self-hosted-runners
    done
    shasum -a 256 "${files[@]}" | cmp - SHA256SUMS
    cat SHA256SUMS
  )
fi
TAG="$tag" python3 - <<'PY'
import os
import re
from pathlib import Path

tag = os.environ['TAG']
page = Path('site/cantrip/releases.html')
readme = Path('README.md')
html = page.read_text()
old = re.search(r'releases/tag/(v\d+\.\d+\.\d+)"', html)[1]
html = html.replace(old, tag)
base = f'https://github.com/misty-step/cantrip/releases/download/{tag}'
if 'cantrip.sigstore.json' not in html:
    html = html.replace('Build provenance</a></li>', 'Build provenance</a></li>\n'
        f'      <li><a href="{base}/cantrip.sigstore.json">Signature bundle</a></li>')
page.write_text(html)
intro, rest = readme.read_text().split('## Inside the app')
readme.write_text(intro.replace(old, tag) + '## Inside the app' + rest)
PY
node site/scripts/cantrip.mjs
