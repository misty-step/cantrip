# Fix Mac Volume Restoration Test, Merge Linker Fix & Ship Signed Desktop Release

## Promises

1. The Mac restores output volume reliably and the signed desktop release gate exercises that behavior without timing workarounds.

## Why
Prior run `4b134584` (`964d79d371`) proved the Mac Swift bridge linker fix works cleanly on Apple silicon (release test link, all 3 Mac account symbols, app retains account bridge, Mac Clippy, `4,691/4,691` Linux tests, and blind review all passed!). The **only** remaining blocker to shipping signed desktop binaries is the `macos-26` volume restoration test failing all 3 attempts in GitHub Actions check [`157167364269`](https://github.com/misty-step/cantrip/actions/runs/50914498270/job/157167364269).

Phaedrus gave explicit greenlight to fix this surgically and publish the signed desktop release on a fresh patch tag (`v3.12.2` or next unused patch version — `v3.12.1` already points to an earlier commit!).

## Required Steps
1. **Inspect exact failure** in GitHub Actions run `50914498270` / job `157167364269` (`macos-26` volume restoration test).
2. **Start from reviewed linker-fix commit `964d79d371`** and make the smallest, cleanest, root-cause fix for the failing Mac volume restoration test (zero blind sleeps, zero disabling real test assertions!).
3. **Verify green on both `macos-26` AND Linux** (all active checks + account bridge symbol check).
4. **Independent blind review** of the exact changed release candidate.
5. **Merge to `master` and publish** the guarded **signed macOS + Linux desktop binaries** on a fresh patch tag (`v3.12.2`+), confirming live published release artifacts before reporting `SETTLED`.

## Constraints
- Strictly `$0`-marginal **`claude-sonnet-5-6` (`medium`)** via Boat Claude Max (zero OpenRouter spend).
- Never bypass real assertions or disable signing guards; stop honestly if any check or signing step fails.
