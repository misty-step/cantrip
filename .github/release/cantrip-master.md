Apple silicon (macOS 15+) and Linux x86-64-v3 (Ubuntu 24.04 or compatible, Vulkan).
For manual installation, download the matching package, SHA256SUMS and
cantrip.sigstore.json. Verify **both** the package and SHA256SUMS:

```sh
gh attestation verify FILE --bundle cantrip.sigstore.json --repo misty-step/cantrip \
  --source-ref refs/heads/master --deny-self-hosted-runners \
  --signer-workflow misty-step/cantrip/.github/workflows/release.yml
```

Check the source commit above and compare the package SHA-256 with the
verified manifest. Quit and back up your installation and data. Replace
the whole signed Cantrip.app in Applications or extract the Linux cantrip
executable into ~/.local/bin. Do not bypass Gatekeeper or run as root.
Automatic updates restart when idle. To roll back, set CANTRIP_DISABLE_UPDATES=1
in the launch environment and restore your previous verified copy and backup.
