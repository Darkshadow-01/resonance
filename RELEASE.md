# Release Checklist

Steps to cut a public beta release of Resonance.

## Release integrity status — NOT READY for public distribution

| Property | Status |
|---|---|
| SHA-256 checksums | **Enabled** — `.github/workflows/release.yml` builds the frontend + Rust release binary and emits `SHA256SUMS.txt` on `v*` tag push and manual dispatch (downloaded from the run's artifacts). |
| Checksum-file signature (GPG) | **Optional / off by default** — the workflow also emits `SHA256SUMS.txt.asc` (a detached signature) *when* the `RELEASE_GPG_PRIVATE_KEY` repository secret is set. Unset today, so releases ship checksums whose origin is not cryptographically proven. |
| Code signing (Linux / macOS / Windows) | **DEFERRED** — no signing credentials exist in this environment or in repository secrets. Builds are unsigned / ad-hoc. |
| Tauri updater | **Enabled** — real minisign keypair (key ID `EA438014ABA39393`), `createUpdaterArtifacts: true`, the public key pinned in `tauri.conf.json`, and one endpoint: this repo's GitHub Releases `latest.json`. `release.yml` runs a cross-platform desktop matrix (`linux-x86_64`, `darwin-aarch64`, `darwin-x86_64`, `windows-x86_64`), builds signed updater bundles where configured, and derives a unified multi-platform `latest.json` and `SHA256SUMS.txt` from the produced artifacts; see “Tauri updater” below. |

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

### Tauri updater — ENABLED

**Status: enabled.** The app checks a single signed file
(`https://github.com/Darkshadow-01/resonance/releases/latest/download/latest.json`)
for a newer version. The check is opt-out in Settings → About (persisted in
`localStorage`, so it survives an update relaunch), sends no identifier, and is
the only network destination besides the user's own server.

**The trust anchor is a keypair only the maintainer holds.** Key ID
`EA438014ABA39393`; the private key lives only in `~/.tauri/resonance.key` and in
repository secrets, never in the repo. If that key is lost, a new keypair must be
generated and the pinned `pubkey` replaced in `tauri.conf.json` — existing
installations will reject anything signed by the old key.

**Cutting an update:**

1. Bump the version in all three places so the tag gate passes:
   `package.json`, `src-tauri/Cargo.toml` (`[package].version`), and
   `src-tauri/tauri.conf.json`. A tag whose version differs from either fails
   `release.yml` before anything is published.
2. Add the release section to `CHANGELOG.md` (`## [x.y.z]`). The workflow uses it
   for the GitHub release body and the updater's `notes`.
3. Commit, then push a matching tag:

   ```bash
   git tag vx.y.z
   git push origin vx.y.z
   ```

4. `release.yml` runs a 4-target desktop matrix (`linux-x86_64`, `darwin-aarch64`, `darwin-x86_64`, `windows-x86_64`) with `npm run tauri -- build`, signs the updater payloads (`.AppImage`, `.app.tar.gz`, `.msi`/`.exe`) with the Tauri updater keypair when `TAURI_SIGNING_PRIVATE_KEY` is configured, and generates — from those exact files — `SHA256SUMS.txt` and a unified multi-platform `latest.json` mapping each platform key to its uploaded asset URL and `.sig`. Nothing is hand-edited.
5. It uploads platform installers (`.deb`, `.AppImage`, `.dmg`, `.app.tar.gz`, `.exe`, `.msi`), matching `.sig` updater signatures, `SHA256SUMS.txt` (and `SHA256SUMS.txt.asc` if `RELEASE_GPG_PRIVATE_KEY` is set), and `latest.json` to the GitHub release. `releases/latest` then serves the new `latest.json`.

**Repository secrets** (Settings → Secrets and variables → Actions):

```bash
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/resonance.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD   # prompt; never committed
# optional: gh secret set RELEASE_GPG_PRIVATE_KEY  # detached-signs SHA256SUMS.txt
```

**What is machine-checked.** `src/lib/utils/__tests__/updater-config.test.ts`
refuses the dangerous half-states — an endpoint with no real pinned `pubkey`, a
placeholder `pubkey`, updater artifacts without an anchor, an endpoint that is
not this repo's Releases URL, or a UI that offers an update while the plugin or
capability is missing. `release.yml` additionally refuses a tag whose version
does not match `package.json` and `tauri.conf.json`.

**Applying an update on Linux requires the AppImage.** The `.deb` is for a normal
install; Tauri's in-place updater only rewrites an AppImage. Verify a release by
running the published AppImage, then publishing the next tag and observing the
prompt → download → restart → version increment.

### CI notes

- `.github/workflows/ci.yml` runs frontend checks, Linux Rust checks, Windows/macOS Rust compilation (`rust-desktop-matrix`), and dependency audits on every PR/push to `master`. It publishes nothing.
- `.github/workflows/release.yml` runs on `v*` tag push (or manual dispatch on a `v*` tag): builds desktop bundles across Linux, macOS (`aarch64` and `x86_64`), and Windows (`x86_64`) via `tauri build`, derives multi-platform `latest.json` and `SHA256SUMS.txt` from the exact artifacts, optionally detached-signs the checksums when `RELEASE_GPG_PRIVATE_KEY` is set, and attaches artifacts to the GitHub release.
- A local `npm run tauri build` now needs `TAURI_SIGNING_PRIVATE_KEY` (and its password) because `createUpdaterArtifacts` is on; an unsigned local bundle is not a supported release path.
- Release artifacts must never contain credentials, keystores, or local config (see pre-release checklist above).
