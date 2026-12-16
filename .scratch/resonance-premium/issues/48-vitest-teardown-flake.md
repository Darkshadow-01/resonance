# 48 — vitest exits 1 on a clean run: worker teardown races onUserConsoleLog

Type: bug
Status: ready-for-agent
Priority: P1
Owner: testing-test-automation-engineer
Blocked by: -

## Problem

Roughly half of local full runs end with the process exiting **1** while every
test passes:

```
EnvironmentTeardownError: [vitest-worker]: Closing rpc while "onUserConsoleLog" was pending
```

Observed since at least slice 18, i.e. **not** introduced by the glass or audio
slices, and it is a reporting/teardown race, not a failure: the same command can
exit 0 on the next run with an identical pass/fail line.

Reported source: `src/lib/stores/__tests__/audio_controller.test.ts` appears in
the message when present, but the message names whichever file happens to log
last, so the file is a symptom and not necessarily the trigger.

Why it matters: a green run that exits 1 is indistinguishable from a real
failure to anything automated — a release gate or an agent reading the exit code
gets a false negative, and the workaround is "read the output and decide by
hand", which no CI job can do. It is also the kind of flake that trains people to
ignore exit codes.

## Files to change

`vitest-setup.js` (console interception, if that is what leaves a pending log
RPC), `vite.config.ts` / `vitest.config.*` (pool + teardown config), possibly
`package.json` scripts and the CI job that runs vitest.

## Implementation approach

1. Reproduce deterministically first: `npx vitest run --no-file-parallelism`
   (the harness slice 8 adopted) and capture the exit code + full stderr over
   ~10 runs, so the fix can be shown to change a measured rate rather than a
   single lucky run.
2. Find whether the pending RPC comes from our own `console` interception in
   `vitest-setup.js` — if we patch `console.log`, restoring it in `afterAll`
   (rather than `afterEach`) is the likely fix.
3. If it is worker teardown in vitest itself, pin the behaviour explicitly
   (`pool: 'forks'` / teardown timeout) rather than adding a retry, and record
   which vitest version fixes it upstream.

Do **not** paper over it with `--passWithNoTests`, an `|| true`, or a retry
count: the exit code has to mean something.

## Evidence required

1. Before/after exit codes over ≥10 full runs at the same command, with the
   observed failure rate stated for both.
2. The full suite green **and** exiting 0, repeated.
3. If a config line is the fix, the reason it is needed is written in the config
   comment (the failure mode, not the setting name).
