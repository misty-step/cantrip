#!/bin/bash
# Render three states of the actual SwiftUI component without opening the microphone.
set -euo pipefail
cd "$(dirname "$0")/.."
sdk=${SDKROOT:-$(xcrun --sdk macosx --show-sdk-path)}
overlay="$sdk/System/iOSSupport"
scratch=$(mktemp -d)
trap 'rm -f "$scratch/preview"; rmdir "$scratch"' EXIT
xcrun swiftc -swift-version 6 -target "$(uname -m)-apple-ios26.0-macabi" -sdk "$sdk" \
    -Fsystem "$overlay/System/Library/Frameworks" -I "$overlay/usr/include" -L "$overlay/usr/lib" \
    -parse-as-library Tests/CapturePanelPreview.swift Brand/Manaburn.swift App/Design.swift App/CapturePanel.swift -o "$scratch/preview"
"$scratch/preview" "${1:?Pass an output PNG path}"
