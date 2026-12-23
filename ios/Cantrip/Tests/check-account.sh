#!/bin/bash
# Swift 6 / Rust FFI round trip. Also runs on Linux, without Xcode or Keychain.
set -euo pipefail
cd "$(dirname "$0")/.."
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
core=../../crates/account
cargo build --manifest-path "$core/Cargo.toml" --locked --lib --features test-vault --target-dir "$scratch/target"
if [[ $(uname) == Darwin ]]; then
    export MACOSX_DEPLOYMENT_TARGET=15.0
fi
swiftc -swift-version 6 -D ACCOUNT_TEST -import-objc-header "$core/account.h" \
    Account/{Vocabulary,Vault,SharedNote,Account}.swift App/Courier.swift Tests/AccountTests.swift "$scratch/target/debug/libcantrip_account.a" \
    -o "$scratch/AccountTests"
"$scratch/AccountTests"
if [[ -f ../../sync/check-apple.mjs ]]; then
    node ../../sync/check-apple.mjs "$scratch/AccountTests"
fi
