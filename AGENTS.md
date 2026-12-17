# Agents

Packages are deep modules: see [src/packages/README.md](./src/packages/README.md) before adding or importing one.

## Agent roster (brief §3)

44 subagents in `.opencode/agents/`, sourced from
[agency-agents](https://github.com/msitarzewski/agency-agents) (MIT). Upstream
frontmatter is rewritten to OpenCode v2 (`description` + `mode: subagent`);
bodies are byte-identical to upstream.

**Cap:** OpenCode registers only ~119 agents and silently drops the rest
([upstream](https://github.com/anomalyco/opencode/issues/27988)) — 44 is well
under it. Do not install a whole `divisions.json` division; pick from the table.

| Brief §3 role                                   | Agent file                            |
| ----------------------------------------------- | ------------------------------------- |
| Agents Orchestrator                             | `agents-orchestrator`                 |
| Codebase Onboarding Engineer                    | `engineering-codebase-onboarding-engineer` |
| Workflow Architect                              | `specialized-workflow-architect`      |
| Senior Project Manager                          | `project-manager-senior`              |
| Sprint Prioritizer                              | `product-sprint-prioritizer`          |
| Reality Checker                                 | `testing-reality-checker`             |
| Product Manager                                 | `product-manager`                     |
| UX Researcher                                   | `design-ux-researcher`                |
| Trend Researcher                                | `product-trend-researcher`            |
| Feedback Synthesizer                            | `product-feedback-synthesizer`        |
| Persona Walkthrough Specialist                  | `design-persona-walkthrough`          |
| UI Designer                                     | `design-ui-designer`                  |
| UX Architect                                    | `design-ux-architect`                 |
| Brand Guardian                                  | `design-brand-guardian`               |
| Visual Storyteller                              | `design-visual-storyteller`            |
| Whimsy Injector                                 | `design-whimsy-injector`              |
| UI Finish-Gate Reviewer                         | `design-ui-finish-gate-reviewer`      |
| Accessibility Auditor                           | `testing-accessibility-auditor`       |
| Senior Developer                                | `engineering-senior-developer`        |
| Software Architect                              | `engineering-software-architect`      |
| Frontend Developer                              | `engineering-frontend-developer`      |
| Desktop App Engineer                            | `engineering-desktop-app-engineer`    |
| Mobile App Builder                              | `engineering-mobile-app-builder`      |
| Mobile Release Engineer                         | `engineering-mobile-release-engineer` |
| Rust Refactoring Specialist                     | `engineering-rust-refactoring-specialist` |
| Database Reliability Engineer                   | `engineering-database-reliability-engineer` |
| Database Optimizer                              | `engineering-database-optimizer`      |
| Performance Benchmarker                         | `testing-performance-benchmarker`     |
| Workflow Optimizer                              | `testing-workflow-optimizer`          |
| Developer Tooling Engineer                      | `engineering-developer-tooling-engineer` |
| Technical Writer                                | `engineering-technical-writer`        |
| Security Architect                              | `security-architect`                  |
| Application Security Engineer                   | `security-appsec-engineer`            |
| Penetration Tester                              | `security-penetration-tester`         |
| AI-Generated Code Security Auditor              | `security-ai-generated-code-auditor`  |
| Secrets & Credential Hygiene Engineer           | `security-secrets-credential-engineer` |
| Identity & Access Engineer                      | `engineering-identity-access-engineer`|
| Privacy Engineer                                | `engineering-privacy-engineer`        |
| Test Automation Engineer                        | `testing-test-automation-engineer`    |
| Evidence Collector                              | `testing-evidence-collector`          |
| Test Results Analyzer                           | `testing-test-results-analyzer`       |
| API Tester                                      | `testing-api-tester`                  |
| Tool Evaluator                                  | `testing-tool-evaluator`              |
| Code Reviewer                                   | `engineering-code-reviewer`           |

**Release Engineer** has no upstream equivalent — §3 directs it to the engineering
roster, so `engineering-mobile-release-engineer` + `security-architect`
(release integrity) cover it.

## Skills

Installed globally in `~/.config/opencode/skills/<name>/SKILL.md` (48 skills from
`trailhq/Trail-Code`, `addyosmani/agent-skills`, `DietrichGebert/ponytail`,
`multica-ai/andrej-karpathy-skills`, `nextlevelbuilder/ui-ux-pro-max-skill`,
`tt-a1i/archify`, `pbakaus/impeccable`, `Leonxlnx/taste-skill` and
`cathrynlavery/diagram-design`; shared across all projects).

- If a task matches a skill, load it with the `skill` tool before acting, and
  follow its workflow exactly — no partial application.
- Match intent to skill automatically:
  - New feature / significant change → `spec-driven-development` →
    `planning-and-task-breakdown` → `incremental-implementation` +
    `test-driven-development`
  - Unclear or underspecified ask → `interview-me`, then re-map
  - Bug / failure / unexpected behavior → `debugging-and-error-recovery`
  - UI / frontend work → `frontend-ui-engineering` plus `ui-ux-pro-max` for
    visual direction (styles, palettes, font pairings, GSAP presets); Svelte 5
    components, a11y, the premium design bar this project requires
  - Design quality / anti-AI-slop polish or critique → `impeccable` (24
    commands: polish, audit, critique, bolder…) and `design-taste-frontend`
  - Styling / shadcn- and Tailwind-style UI → `ui-styling`
  - Design tokens / component specs → `design-system`; brand assets → `brand`,
    `banner-design`, `slides`
  - Review before merge → `code-review-and-quality`
  - Refactor / readability → `code-simplification`, guided by `karpathy-guidelines`
  - Smallest correct change → `ponytail`
  - Architecture / interface design → `api-and-interface-design` +
    `documentation-and-adrs`
  - Performance → `performance-optimization`
  - Security → `security-and-hardening`
  - Ship / release → `shipping-and-launch`

## Agent skills

### Issue tracker

Local markdown in `.scratch/`. See `docs/agents/issue-tracker.md`.

### Triage labels

Default labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context. `CONTEXT.md` at root + `docs/adr/`. See `docs/agents/domain.md`.

<!-- graft:start -->
## Graft — repo context graph

This repo is indexed in `graft/`: small linked markdown nodes that explain each
system and carry exact file:line spans, kept in sync with the code through git.

For ANY task here — understanding how something works, finding where code lives,
or scoping a change — get context from the graph before grepping or opening
source files. Re-ask freely (it's cheap) and reuse literal identifiers you
already have (symbol, error string, file name) as the query. New to this repo?
Run `graft map` first — a token-budgeted orientation (dir clusters, hubs,
hotspots), no LLM, no key.

- Run `graft ask "<your question>" --source` → ranked nodes with the relevant
  code spans inlined (each hit's ≤8-line crux by default; `--full` for whole
  definitions when the crux isn't enough). Match the tool to the task shape:
  for understanding or editing, the top node IS the answer — cite its
  `covers:` file:line spans and edit straight from `--source`. For
  exhaustive tasks ("every occurrence / every caller of this pattern"), ranked
  results are top-N, not complete — run `graft grep "<literal>"` instead
  (exhaustive over indexed files, grouped by enclosing symbol), falling back
  to raw `grep -rn` only for unindexed files.
- `graft skeleton <file>` → every definition's signature + span, ~10× cheaper
  than reading the file; use it to skim an API surface.
- `graft callers <symbol>` gives precomputed, exact edges — who calls this.
  Add `--direction out` for what it calls, or `--depth N` to walk
  transitively for the full blast radius. For structural questions, skip
  ranking and use this directly.
- Or browse: `graft/INDEX.md` lists every node; follow the links.
- Monorepos and folders of multiple repos rank fairly across sub-projects —
  hits carry `[scope/]` labels naming which one they're from. Narrow with
  `graft ask "<task>" --in <scope>/` once you know where you're working.

If a returned span is truncated ("+N more lines"), open the file at that exact
range before finalizing. Only open source files when a node genuinely lacks a
needed detail, and then at the exact file:line the node points to — never
re-read whole files.

After big code changes, refresh the graph with `graft build` (deterministic,
no API key, $0).
<!-- graft:end -->
