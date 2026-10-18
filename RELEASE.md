# Release Checklist

Steps to cut a public beta release of Resonance.

## Release integrity status — NOT READY for public distribution

| Property | Status |
|---|---|
| SHA-256 checksums | **Enabled** — `.github/workflows/release.yml` builds the frontend + Rust release binary and emits `SHA256SUMS.txt` on `v*` tag push and manual dispatch (downloaded from the run's artifacts). |
| Checksum-file signature (GPG) | **Optional / off by default** — the workflow also emits `SHA256SUMS.txt.asc` (a detached signature) *when* the `RELEASE_GPG_PRIVATE_KEY` repository secret is set. Unset today, so releases ship checksums whose origin is not cryptographically proven. |
| Code signing (Linux / macOS / Windows) | **DEFERRED** — no signing credentials exist in this environment or in repository secrets. Builds are unsigned / ad-hoc. |
| Tauri updater | **NOT READY / NOT ENABLED** — no signing keypair, no `createUpdaterArtifacts`, no pinned `pubkey`, no `latest.json` endpoint. Auto-update must not be advertised; see “Tauri updater” below for the exact enablement steps. |

Until signing credentials exist, publish only as an explicitly **unsigned** beta with checksums attached. The one integrity property that *can* be turned on today is the detached GPG signature over `SHA256SUMS.txt` — it costs one secret and no code change, and it upgrades “the digests match” to “the digests came from the release key”.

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
cargo deny check licenses bans sources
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
git push origin master
git push origin v0.1.0-beta.1
```

Then on GitHub:

1. Create a new release from tag `v0.1.0-beta.1`.
2. Mark it as a **prerelease**.
3. Paste the release notes from `CHANGELOG.md` or the drafted GitHub release notes.
4. Attach verified build artifacts if the release workflow produces them.
5. Publish SHA-256 checksums next to every attached artifact (see below).
6. Never attach artifacts containing credentials, development databases, or local configuration.

## Checksums and verification

The release workflow generates `SHA256SUMS.txt` over every collected artifact,
and — when `RELEASE_GPG_PRIVATE_KEY` is set — an armored detached signature
`SHA256SUMS.txt.asc` over that file.

Users verify a download with the script in this repository:

```bash
# In the directory holding the downloaded files:
scripts/verify-release.sh
```

It checks the signature (refusing to fall back to digests-only when a `.asc` is
present, because a silent downgrade is the failure mode worth preventing), then
checks every artifact digest, reporting how many listed files were not
downloaded. Exit codes: `0` verified, `1` mismatch, `2` cannot verify.

To enable the signature, set the repository secret:

```bash
gpg --armor --export-secret-keys <KEY_ID>   # → RELEASE_GPG_PRIVATE_KEY
# publish the matching public key in the release notes / SECURITY.md
gpg --armor --export <KEY_ID>               # ← what users import to verify
```

### What the signature does and does not prove

- **Proves:** the `SHA256SUMS.txt` in your hands was produced by whoever holds
  the release key, and every artifact you downloaded matches a digest in it.
- **Does not prove:** that the *binary* is signed — it is not (see above). A
  matching digest means "this is the file the release key vouched for", not
  "the OS trusts this code". That is the honest state of an unsigned beta, and
  it is why the app must keep saying so rather than implying otherwise.

Manual verification, without the script:

```bash
sha256sum -c SHA256SUMS.txt      # Linux
shasum -a 256 -c SHA256SUMS.txt  # macOS
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
```

## Code signing — DEFERRED (env-based, no secrets in repo)

**Status: not enabled.** No signing credentials exist in this environment or in CI, and no signed artifacts are produced today. The env vars below are the *mechanism to enable later*: signing is configured entirely through environment variables / repository secrets. Never commit certificates, keystores, or passwords.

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

### Tauri updater — NOT YET ENABLED

**Status: not enabled.** No keypair, no pinned public key, no updater plugin, no `latest.json` endpoint. Do not advertise auto-update. The steps below are the exact sequence to enable it later — each step is currently a “not yet enabled” placeholder:

1. **Generate the signing keypair** (once, offline; never commit the private key):

   ```bash
   npm run tauri signer generate -w ~/.tauri/resonance.key
   # prints the PUBLIC key; the private key stays in ~/.tauri/resonance.key
   ```

2. **Emit updater artifacts at build time** — `src-tauri/tauri.conf.json` → `bundle`:

   ```json
   "createUpdaterArtifacts": true
   ```

3. **Pin the public key and endpoint** — `src-tauri/tauri.conf.json`:

   ```json
   "plugins": {
     "updater": {
       "pubkey": "<PUBLIC_KEY_FROM_STEP_1>",
       "endpoints": ["https://<release-host>/resonance/latest.json"]
     }
   }
   ```

   The `pubkey` pin is the trust anchor: without it, whoever controls the endpoint controls code execution on user machines. Never ship an updater without it.

4. **Add the updater plugin to the app** — `src-tauri/Cargo.toml`: `tauri-plugin-updater = "2"`; register `.plugin(tauri_plugin_updater::Builder::new().build())` in `lib.rs`; grant its capability in `src-tauri/capabilities/`.

5. **Sign during the build** — repository secrets:

   ```bash
   export TAURI_SIGNING_PRIVATE_KEY="..."        # contents/path of ~/.tauri/resonance.key
   export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="..." # empty if the key has no passphrase
   ```

   `tauri build` then writes a `.sig` next to each updater artifact.

6. **Publish `latest.json`** next to the artifacts (exact shape):

   ```json
   {
     "version": "0.1.0-beta.2",
     "notes": "Fixes …",
     "pub_date": "2026-10-03T12:00:00Z",
     "platforms": {
       "linux-x86_64": {
         "signature": "<contents of the .sig file>",
         "url": "https://<release-host>/resonance_0.1.0-beta.2_amd64.AppImage.tar.gz"
       },
       "darwin-aarch64": {
         "signature": "<contents of the .sig file>",
         "url": "https://<release-host>/Resonance_aarch64.app.tar.gz"
       },
       "windows-x86_64": {
         "signature": "<contents of the .sig file>",
         "url": "https://<release-host>/resonance_0.1.0-beta.2_x64-setup.nsis.zip"
       }
     }
   }
   ```

7. **Verify before announcing**: install the current build, publish a newer `latest.json`, confirm the in-app update prompt appears, the signature validates against the pinned `pubkey`, and the installed version increments.

All of the above is **not yet enabled** — releases today are plain artifacts + `SHA256SUMS.txt` only.

**Why exactly it is still unset, and what is machine-checked.** Steps 2–4 are deliberately *not* pre-applied with placeholders, and the reason is a hard prerequisite, not inertia: a `.sig` artifact needs `TAURI_SIGNING_PRIVATE_KEY` (so `createUpdaterArtifacts: true` makes an unsigned `tauri build` **fail**), and the `pubkey` is the trust anchor for the whole update channel — committing a placeholder would configure the app to trust a key no one holds, which is strictly worse than no updater. The enable is therefore gated on a keypair only a maintainer can create (step 1). What *is* landed is the fail-closed guard, `src/lib/utils/__tests__/updater-config.test.ts`: it reads `src-tauri/tauri.conf.json` and refuses the dangerous half-states — an `endpoints` list with no real pinned `pubkey`, a `pubkey` that is empty or a placeholder, `createUpdaterArtifacts: true` with no `pubkey` — and it keeps this section's "not enabled" wording in sync with the config. So the flip (step 1 → steps 2–4 → step 5 secrets → step 7 verification) cannot be done partially: either the config is untouched, or it carries a real anchor and the guard passes.

### CI notes

- `.github/workflows/ci.yml` runs frontend checks, Rust checks, and dependency audits on every PR/push to `master`. It publishes nothing.
- `.github/workflows/release.yml` runs on `v*` tag push and manual dispatch: builds the frontend + Rust release binary, collects artifacts (including any `src-tauri/target/release/bundle/**` output a future `tauri build` produces), generates `SHA256SUMS.txt`, and — when `RELEASE_GPG_PRIVATE_KEY` is set — signs it into `SHA256SUMS.txt.asc`. It does **not** publish. Code-signing env vars belong in repository secrets when signing is enabled per the sections above.
- Verify unsigned builds locally before wiring CI: `npm run tauri build` with no signing env should still succeed (ad-hoc).
- Release artifacts must never contain credentials, keystores, or local config (see pre-release checklist above).
