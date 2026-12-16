#!/bin/bash
# Native storage test. Never opens a microphone, contacts a provider or installs the app.
set -euo pipefail
cd "$(dirname "$0")"
scratch=$(mktemp -d)
trap 'rm -f "$scratch/ArchiveTests" "$scratch/LibraryTests"; rmdir "$scratch"' EXIT
xcrun swiftc -swift-version 6 App/Archive.swift Shared/Transfer.swift Tests/ArchiveTests.swift \
    -o "$scratch/ArchiveTests"
"$scratch/ArchiveTests"
Tests/check-queue.sh
Tests/check-edits.sh
xcrun swiftc -swift-version 6 -target "$(uname -m)-apple-macosx26.0" \
    App/Archive.swift App/Library.swift App/Notebook.swift App/Edits.swift Tests/LibraryTests.swift \
    -o "$scratch/LibraryTests"
"$scratch/LibraryTests"
