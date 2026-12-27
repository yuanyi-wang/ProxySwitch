## What changed

<!-- One or two sentences. -->

## Checklist

- [ ] `cargo test --lib` passes.
- [ ] No new dependency, or the new dependency is permissive-licensed and added
      to `deny.toml` only after review.
- [ ] This change does **not** touch security-sensitive code — or it does, and I
      have explained the security impact below:
      `src/proxy.rs` (registry writes), `src/wifi.rs` (SSID detection),
      `src/store.rs` (config persistence), `src/config.rs` (validation),
      `scripts/sign.ps1`, or `.github/workflows/`.
- [ ] No secrets, private keys, PFX files, or real Wi‑Fi names are included.

## Security impact

<!-- Required if the change touches the files listed above. Otherwise "None". -->
