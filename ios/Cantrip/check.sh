#!/bin/bash
# Native storage test. Never opens a microphone, contacts a provider or installs the app.
set -euo pipefail
cd "$(dirname "$0")"
scratch=$(mktemp -d)
trap 'rm -f "$scratch/AccountTests" "$scratch/ArchiveTests" "$scratch/LibraryTests" "$scratch/ConnectionTests"; rmdir "$scratch"' EXIT
xcrun swiftc -swift-version 6 App/Archive.swift Shared/Transfer.swift Tests/ArchiveTests.swift \
    -o "$scratch/ArchiveTests"
"$scratch/ArchiveTests"
Tests/check-queue.sh
Tests/check-edits.sh
xcrun swiftc -swift-version 6 -target "$(uname -m)-apple-macosx26.0" \
    App/Archive.swift App/Provider.swift App/Library.swift App/Notebook.swift App/Edits.swift Tests/LibraryTests.swift \
    -o "$scratch/LibraryTests"
"$scratch/LibraryTests"
xcrun swiftc -swift-version 6 -target "$(uname -m)-apple-macosx26.0" \
    App/Archive.swift App/Library.swift App/Edits.swift App/Provider.swift App/FolderArchive.swift \
    Tests/ConnectionTests.swift -o "$scratch/ConnectionTests"
"$scratch/ConnectionTests"
xcrun swiftc -swift-version 6 -D ACCOUNT_TEST Account/{Vault,LibrarySync,Account}.swift Tests/AccountTests.swift -o "$scratch/AccountTests"
"$scratch/AccountTests"
if [[ -f ../../sync/check-apple.mjs ]] && command -v node >/dev/null && node -e 'require("node:sqlite")' 2>/dev/null; then
    node ../../sync/check-apple.mjs "$scratch/AccountTests"
fi
