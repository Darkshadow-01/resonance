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
5. Never attach artifacts containing credentials, development databases, or local configuration.

## Post-release

- Verify published artifact checksums or signatures if available.
- Perform a clean-install smoke test.
- Monitor issue reports and security reports.
- Announce known limitations.
- Record any hotfixes under `[Unreleased]` in `CHANGELOG.md`.
- Prioritize Tauri E2E CI and release signing after beta feedback.
