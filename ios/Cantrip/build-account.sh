#!/bin/bash
# Called by the app target only. Build the actual device/simulator slices into
# DerivedData so parallel archives and local desktop builds never share outputs.
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
command -v rustup >/dev/null || { echo "error: Install stable Rust via rustup to build Cantrip."; exit 1; }
cd "$SRCROOT/../../crates/account"
export CARGO_TARGET_DIR="$DERIVED_FILE_DIR/account-target"
# Xcode sets SDKROOT for the app, not for Cargo's host-side build scripts.
unset SDKROOT
slices=()
for arch in $ARCHS; do
    case "$PLATFORM_NAME:$arch" in
        iphoneos:arm64) target=aarch64-apple-ios ;;
        iphonesimulator:arm64) target=aarch64-apple-ios-sim ;;
        iphonesimulator:x86_64) target=x86_64-apple-ios ;;
        *) echo "error: Unsupported Cantrip target $PLATFORM_NAME:$arch"; exit 1 ;;
    esac
    rustup target add "$target"
    cargo build --locked --release --lib --target "$target"
    slices+=("$CARGO_TARGET_DIR/$target/release/libcantrip_account.a")
done
xcrun lipo -create "${slices[@]}" -output "$DERIVED_FILE_DIR/libcantrip_account.a"
