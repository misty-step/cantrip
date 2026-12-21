#!/usr/bin/env bash
# Run from a clean checkout at the released master commit. Only edits local links.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=misty-step/cantrip
tag=v3.12.1
sha=$(git rev-parse HEAD)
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
python3 - <<'PY'
from pathlib import Path

page = Path('site/cantrip/releases.html')
readme = Path('README.md')
html = page.read_text().replace('v3.8.2', 'v3.12.1').replace(
    'Clean and Elevate accept the first complete edit.',
    'Choose a recording indicator and customize your edits.').replace(
    'Build provenance</a></li>',
    'Build provenance</a></li>\n      <li><a href="https://github.com/misty-step/cantrip/releases/download/v3.12.1/cantrip.sigstore.json">Signature bundle</a></li>')
intro, rest = readme.read_text().split('## Inside the app')
text = intro.replace('v3.8.2', 'v3.12.1').replace('from v3.8.1', 'from v3.8.2')
text += '## Inside the app' + rest.replace('The public Mac download predates pairing. ', '')
text = text.replace('These screenshots show the source build. The Stipple', 'The Stipple').replace('are newer than v3.8.2.', 'are available in v3.12.1.')
page.write_text(html)
readme.write_text(text)
PY
node site/scripts/cantrip.mjs
