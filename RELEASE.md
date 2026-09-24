# Release Checklist

Steps to cut a public beta release of Resonance.

## Pre-release checks

Run all verification commands and confirm they pass:

```bash
npm ci
npm run check
npm run lint
npm run test
npm run build
npm run format:check
npm audit --audit-level=high

cd src-tauri
cargo fmt -- --check
cargo check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
cargo audit
```

Also confirm:

- [ ] Clean or intentionally reviewed `git status`.
- [ ] `CHANGELOG.md` reviewed and accurate.
- [ ] `SECURITY.md` reviewed and accurate.
- [ ] Application version fields are consistent (`package.json`, `tauri.conf.json`, `Cargo.toml`).
- [ ] No secrets, tokens, or credentials present in artifacts or release notes.

## Version and commit

The application version remains `0.1.0`. The prerelease identifier is represented by the git tag, not the embedded version string.

```bash
git status
git add CHANGELOG.md SECURITY.md RELEASE.md
git commit -m "chore: prepare Resonance 0.1.0-beta.1"
```

## Tag and release

Create the tag only after all checks pass and the commit is reviewed:

```bash
git tag -a v0.1.0-beta.1 -m "Resonance 0.1.0-beta.1"
git push origin main
git push origin v0.1.0-beta.1
```

Then on GitHub:

1. Create a new release from tag `v0.1.0-beta.1`.
2. Mark it as a **prerelease**.
3. Paste the release notes from `CHANGELOG.md` or the drafted GitHub release notes.
4. Attach verified build artifacts if the release workflow produces them.
5. Publish SHA-256 checksums next to every attached artifact (see below).
6. Never attach artifacts containing credentials, development databases, or local configuration.

## Checksums

After building, generate and publish checksums so users can verify downloads:

```bash
# From the directory that holds the release artifacts:
sha256sum * > SHA256SUMS
# Or on macOS:
shasum -a 256 * > SHA256SUMS
```

- Attach `SHA256SUMS` to the GitHub release alongside the binaries.
- Publish the same digest string in the release notes body (optional but recommended).
- Users verify with `sha256sum -c SHA256SUMS` (Linux) or `shasum -a 256 -c SHA256SUMS` (macOS).

## Code signing (env-based, no secrets in repo)

Signing is configured entirely through environment variables. Never commit certificates, keystores, or passwords.

### Linux (deb / AppImage)

```bash
export LINUX_SIGNING_KEY_ID="..."        # GPG key id (optional; deb)
export LINUX_SIGNING_KEY_PASSPHRASE="..." # if key requires passphrase
```

Deb packages are signed with `dpkg-sig` or the Tauri updater signing key when publishing AppImage updates.

### macOS (app / dmg)

```bash
export APPLE_SIGNING_IDENTITY="Developer ID Application: ..."  # codesign identity
export APPLE_ID="..."                                          # for notarization (optional)
export APPLE_PASSWORD="..."                                    # app-specific password or team token
export APPLE_TEAM_ID="..."
export APPLE_API_ISSUER="..."
export APPLE_API_KEY_PATH="/path/to/AuthKey.p8"
```

If `APPLE_SIGNING_IDENTITY` is unset, Tauri builds ad-hoc (unsigned) — fine for local testing, not for public distribution.

### Windows (nsis)

```bash
export WINDOWS_SIGNING_CERTIFICATE="..." # path to .pfx or base64 cert
export WINDOWS_SIGNING_PASSWORD="..."    # cert password
```

Or use `signtool` manually after `tauri build`.

### Updater (optional)

```bash
export TAURI_SIGNING_PRIVATE_KEY="..."        # ed25519 private key (base64 or file path)
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="..."
```

Generate with `pnpm tauri signer generate -w ~/.tauri/resonance.key`. Public key goes into `tauri.conf.json` → `plugins.updater.pubkey`. Do not commit the private key.

### CI notes

- `.github/workflows/ci.yml` runs frontend checks, Rust checks, and dependency audits on every PR/push to `main`. It does **not** publish signed installers yet — signing env vars above belong in repository secrets when a release workflow is added.
- No GitHub Actions **release** workflow exists yet; when added, inject the signing env vars via repository secrets and emit `SHA256SUMS` as part of the job.
- Verify unsigned builds locally before wiring CI: `npm run tauri build` with no signing env should still succeed (ad-hoc).
- Release artifacts must never contain credentials, keystores, or local config (see pre-release checklist above).
