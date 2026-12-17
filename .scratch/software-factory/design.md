# Software factory — design

Problem: tickets marked `ready-for-agent` wait for a human to start a session, and
PRs wait for a human to review them. This design covers the smallest loop that turns
a ready ticket into a reviewed PR a human merges. It is a design only — nothing here
is wired up yet.

Precondition: the repository has **no git remote** and its ticket tracker is local
markdown in `.scratch/` (`docs/agents/issue-tracker.md`). A remote runner cannot
observe local files, so the design assumes the repo is hosted on GitHub and tickets
move to GitHub Issues (or are mirrored there by a sync task). If the repo stays
local-only, the orchestrator and runner must be a local daemon instead — not this
design.

## Slots

| Slot                   | Product                                               | Why                                                                                                                 |
| ---------------------- | ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| Ticket tracker         | GitHub Issues                                         | Off-the-shelf, trigger-capable (labels) and visible to outside users. `.scratch/` markdown cannot trigger a run.    |
| Ticket source          | none initially                                        | Humans file issues. Revisit when there is a feedback button or a monitor.                                          |
| Git host               | GitHub                                                | Hosts branches, draft PRs, reviews and Actions. Requires adding a remote.                                          |
| Orchestrator           | GitHub Actions + labels                               | Issues labeled `ready-for-agent` start an implementer run; PR events start review; concurrency group per issue/PR.  |
| Runner                 | GitHub Actions `ubuntu-latest`                        | Disposable; nothing survives a run except commits, labels, PR comments and Actions logs.                            |
| Observability platform | deliberate none                                       | Actions run pages + ticket/PR comments are enough; a run reports through the ticket tracker and git host only.      |

## Tasks

### Automated review (start here — smallest blast radius)

1. **Trigger:** a PR opens, or its head commit changes, and it has no review for that SHA.
2. **Does:** a fresh run reads the diff against the base and the originating ticket, checks
   it against the repo standards and the ticket, and posts a pass/fail review. It writes
   no code.
3. **Triggers next:** a rework run on fail; on pass it ends and the PR waits for a human.
4. **Where a human re-enters:** the human merges, or overrides a fail.
5. **What stops duplicate work:** the reviewed head SHA is recorded (PR comment/check);
   the concurrency group per PR cancels a stale run; one run per SHA.

### Implementer

1. **Trigger:** a human applies `ready-for-agent` to an issue.
2. **Does:** claims the issue by applying `in-progress` and commenting the run link,
   builds it on a branch until the repo checks pass, and opens a draft PR linking the
   ticket. Never pushes to `master`.
3. **Triggers next:** automated review.
4. **Where a human re-enters:** reviews the PR; a run that cannot finish ends with
   `needs-human`.
5. **What stops duplicate work:** the orchestrator applies `in-progress` before starting
   and refuses to start on an issue that already has it; concurrency group per issue.

### Rework

1. **Trigger:** an automated review run fails a PR.
2. **Does:** fixes only the findings the review named and pushes to the same branch.
3. **Triggers next:** automated review again.
4. **Where a human re-enters:** after 3 failed review rounds the PR gets `ready-for-human`
   and the loop stops.
5. **What stops duplicate work:** per-PR concurrency group; round count is read from PR
   comments; no rework while a review for the current SHA is pending.

## Brakes and throttle

- **Automated checks:** the existing required CI gate (`ci-success`) must pass before a PR
  leaves draft.
- **Automated review:** an independent run; it is the first task to turn on.
- **Human review:** every PR waits for a human before merge; start with review-only for a
  trial period, then enable the implementer.
- **Throttle:** one ticket at a time at first (human labels one issue); no cron triggers.

## Ticket source duplication rule

A ticket source (when added) must search open issues for an existing marker (e.g. the
source id in the title/body) and comment there instead of filing a duplicate. Not built
yet because the initial ticket source is `none`.
