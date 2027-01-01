#!/bin/bash
# Synthetic WAV files, injected speech results. No microphone, model download or playback.
set -euo pipefail
cd "$(dirname "$0")/.."
scratch=$(mktemp -d)
trap 'rm -f "$scratch/QueueTests"; rmdir "$scratch"' EXIT
xcrun swiftc -swift-version 6 -target "$(uname -m)-apple-macosx26.0" \
    Account/Vocabulary.swift App/Archive.swift App/Edits.swift App/Speech.swift App/Provider.swift App/TranscriptionQueue.swift \
    App/RecordingShortcuts.swift Tests/QueueTests.swift -o "$scratch/QueueTests"
"$scratch/QueueTests"
