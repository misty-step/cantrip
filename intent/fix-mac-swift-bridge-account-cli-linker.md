# Fix macOS Swift Bridge Linker Error in `test "account_cli"` (Verify-Only)

## Promises

1. The account CLI test links in a release build on Apple silicon while the app retains its Swift account bridge.

## Why
On `master` (`e3c97b2e`), `Release Cantrip desktop` run `50867920401` passed Linux checks and Mac Clippy, but failed in `check (macos-26)` when linking the `hex` integration test target `account_cli`:

```
Undefined symbols for architecture arm64:
  "_cantrip_peer", referenced from:
      CantripAccountBridge.PeerClient.request(_: Swift.String, _: Swift.String, key: Swift.String?) throws -> CantripAccountBridge.PeerState in cantrip_account.o
  "_cantrip_peer_free", referenced from:
      $defer #1 () -> () in CantripAccountBridge.PeerClient.request(_: Swift.String, _: Swift.String, key: Swift.String?) throws -> CantripAccountBridge.PeerState in cantrip_account.o
error: could not compile `hex` (test "account_cli") due to 1 previous error
```

`build.rs` currently emits `cargo:rustc-link-arg=<out>/cantrip_account.o` globally for every target in the `hex` crate, while `tests/account_cli.rs` is gated `#![cfg(target_os = "linux")]` and therefore never pulls in `cantrip_account::cantrip_peer` / `cantrip_peer_free` on macOS (unlike the desktop binary, which retains those symbols in `src/cantrip/account/mac.rs`).

## Goal
Ensure all `hex` macOS targets (binaries, library, and every test target including `account_cli`) compile and link cleanly on `aarch64-apple-darwin` without losing `CantripAccountBridge` functionality or breaking Linux/Windows builds.

## Scope & Approval Gate (CRITICAL)
- **Branch + preview/CI checks only.** Do **NOT** merge to `master`/production.
- Do **NOT** bump release versions, create tags, touch Apple signing secrets, or publish GitHub Release binaries.
- Owner approval is required before any merge to `master` or release publish.

## Constraints
- Keep `cantrip_account::cantrip_peer` and `cantrip_peer_free` linked and working in the macOS app binary (`cantrip`) and any target that calls `CantripAccountBridge`.
- Do not skip, delete, or weaken `tests/account_cli.rs` on Linux or disable macOS test compilation in `check (macos-26)` / `Release Cantrip desktop`.
- Keep changes minimal and idiomatic to Cargo / `build.rs` (for example, linking `cantrip_account.o` only for targets that actually require it, or ensuring the FFI archive is properly linked — choose the cleanest subtraction-first fix).
- Do not modify `cantrip.mistystep.io`, iOS targets, or unrelated Swift bridges unless required by the same bug class.

## Acceptance Criteria
1. PR/branch opened against `master` (NOT merged) with a clean, minimal diff.
2. Exact failing command from `50867920401` (`cargo test --no-run --locked` across `hex`, `scrawl-router`, `scrawl-capture`, `capture-core` on macOS arm64 — including `test "account_cli"`) passes, or exact macOS CI workflow (`check-macos.yml` / equivalent branch check) passes green.
3. Linux checks remain green (`account_cli` still runs and passes on Linux) and macOS `cantrip` binary still links `CantripAccountBridge` symbols.
4. Independent blind reviewer verifies the diff and CI evidence against this intent, explicitly confirming no release or merge occurred.