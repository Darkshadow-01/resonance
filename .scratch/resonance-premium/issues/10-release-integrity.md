    # 10 — Release integrity groundwork

    Type: task
    Status: resolved
    Priority: P0
    Owner: security-architect, project-manager-senior
    Blocked by: 39

    ## Problem

    No signing/updater/release workflow; no git remote; `aurora-debug.apk` previously in root (now removed — confirm ignore rules); placeholder author metadata; no CI checksums.

    ## Files to change

    .gitignore, `.github/workflows/ci.yml` (+ release workflow), `src-tauri/tauri.conf.json` author fields, `RELEASE.md`, `README.md`

    ## Implementation approach

    Add CI job producing SHA256SUMS for build artifacts. Remove placeholder author metadata. Extend ignore rules for *.apk, build outputs. Document explicitly: signing/updater deferred until credentials exist (add Tauri updater key-pinning instructions + `latest.json` shape to RELEASE.md, mark NOT READY for public distribution).

    ## Acceptance criteria

    - CI emits SHA256 checksums
- no build artifacts tracked
- author metadata real or removed
- updater/signing status explicitly documented

    ## Tests required

    Workflow lint (actionlint if available); git ls-files check for artifacts; grep placeholder author.

    ## CI gate

    CI job

    ## Evidence required

    workflow diff; checksum job output
