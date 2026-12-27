#!/bin/bash
# Run on macOS with the Apple command-line tools. Pass --live for an optional
# on-device model check with synthetic text. No network providers or microphone.
set -euo pipefail
cd "$(dirname "$0")/.."
scratch=$(mktemp -d)
trap 'rm -f "$scratch/EditTests" "$scratch/english-openers.txt"; rmdir "$scratch"' EXIT
cp ../../resources/english-openers.txt "$scratch/"
xcrun swiftc -swift-version 6 -target "$(uname -m)-apple-macosx26.0" \
    App/Archive.swift App/Edits.swift Tests/EditTests.swift -o "$scratch/EditTests"
"$scratch/EditTests" "$@"
