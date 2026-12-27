# Fix macOS Signing Keychain (Developer ID G2 CA & Chain Diagnostics) and Ship Signed Release

## Promises

1. Verify the Developer ID chain in the release keychain and report any signing failure without revealing secrets.

## Why
Release workflow `50952984602` attempt 2 passed **`plan`, `linux`, `mac`, `check (ubuntu-24.04)`, and ALL `5,044/5,044` tests on `check (macos-26)`**! The sole failure is in `.github/release/cantrip-sign-mac.sh` line 56 (`sign-mac`):
> `Expected exactly one matching Developer ID Application identity.`

## Required Changes
1. Inspect `.github/release/cantrip-sign-mac.sh` around lines 40–60.
2. **Import Apple's official public Developer ID G2 intermediate CA (`https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer`)** into the fresh ephemeral signing keychain (verifying download/DER cleanly and keeping system keychains in the search list for trust validation).
3. Emit strictly **non-secret** diagnostics if identity resolution still fails (total identities imported, valid count, whether expired/revoked/untrusted, whether cert CN starts with `Developer ID Application:` and matches `CANTRIP_TEAM` — **never** print raw `.p12`, password, private key, or full PEM/cert bytes!).
4. Run blind review on the workflow change, merge to `master`, and run the guarded **signed macOS + Linux release** (using `v3.12.3` if `v3.12.2` tag already exists on `master`, per repo convention).
5. If the non-secret diagnostic proves the `.p12` itself is expired, revoked, wrong cert type, or wrong `CANTRIP_TEAM`, stop honestly without disabling signing guards and report that exact non-secret finding so the owner can rotate the secret!

## Constraints
- Strictly `$0`-marginal **`claude-sonnet-5-6` (`medium`)** via Boat Claude Max (zero OpenRouter spend).
- Zero secret leaks; never disable signing, notarization, or verification guards.
