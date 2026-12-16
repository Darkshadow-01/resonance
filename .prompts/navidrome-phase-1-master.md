# Navidrome Client — Master Prompt

## Overview

This prompt governs the workflow for building Resonance, a premium Subsonic/Navidrome desktop client. Follow Steps 0–6 for each phase of work.

## Prerequisites

- Project: Resonance (`com.darkshadow.resonance`)
- Stack: Tauri v2, SvelteKit (Svelte 5), TypeScript, Rust, SQLite
- Docs: `docs/PRD.md`, `docs/TRD.md`, `docs/memory.md`, `docs/implementation-plan.md`
- Skills: graphify, ponytail, ui-ux-pro-max, rtk

## Step 0: Workspace Discovery

1. Scan directory structure: `find . -not -path '*/node_modules/*' -not -path '*/.git/*' -not -path '*/target/*' -not -path '*/.svelte-kit/*'`
2. Read key config: `package.json`, `Cargo.toml`, `tauri.conf.json`, `svelte.config.js`, `tsconfig.json`, `opencode.json`
3. List Rust source: `ls src-tauri/src/`
4. List TypeScript source: `find src -name "*.ts" -o -name "*.svelte" | head -60`
5. Verify tooling: `node -v && npm -v && cargo --version && rustc --version`
6. Verify tests: `npm test && cargo test`
7. Verify typecheck: `npm run check`

## Step 1: Memory Review

1. Read `docs/memory.md` — existing decisions
2. Read `memory/*.md` — durable context (decisions, architecture, api-contracts, constraints)
3. Validate decisions against current implementation
4. Flag any stale or conflicting decisions

## Step 2: Doc Grilling

1. Read `docs/PRD.md` — product requirements
2. Read `docs/TRD.md` — technical requirements
3. Read `docs/implementation-plan.md` — phase status
4. Cross-check: Do docs match implementation?
5. Identify: conflicts, outdated assumptions, missing constraints, risks, unknowns
6. Output: `docs/GRILL_[DATE].md` with findings

## Step 3: Phase Spec

1. Create `docs/PHASE_[N]_SPEC.md` with:
   - Functional requirements (FR-001, FR-002, ...)
   - Non-functional requirements
   - Data model (if new tables/fields)
   - API contracts (Subsonic endpoints, IPC commands)
   - Architecture (new modules, file structure)
   - Gaps list (what's missing vs spec)
   - Deferred work (out of scope for this phase)

## Step 4: Living Document Updates

1. Update `docs/PRD.md` — ensure platform, features, non-goals are accurate
2. Update `docs/TRD.md` — ensure file structure, commands, architecture match code
3. Update `docs/implementation-plan.md` — mark completed phases, update status
4. Update `docs/memory.md` — add new decisions, remove stale ones
5. Update `memory/*.md` — architecture, api-contracts, constraints as needed

## Step 5: To-Tickets

For each gap or feature in the phase spec, create a ticket:

```
### TICKET-[ID]: [Title]

**Purpose:**
[Why this ticket exists]

**Scope:**
- [What's included]

**Out of scope:**
- [What's not included]

**Files likely affected:**
- [file paths]

**Dependencies:**
- [blocking tickets]

**Blockers:**
- [what must be true before starting]

**Implementation notes:**
- [specific guidance]

**Tests:**
- [how to verify]

**Acceptance criteria:**
- [ ] [criterion 1]
- [ ] [criterion 2]

**Documentation updates:**
- [which docs need updating]

**Definition of done:**
- Code change
- Tests pass
- Docs updated
- Review
- No unrelated changes
```

## Step 6: Build Order

1. Identify vertical slices (each ticket should be independently deployable)
2. Order by dependency chain (no circular dependencies)
3. Recommend shortest safe build order
4. Present to user for confirmation

## Conventions

- Read `CONTEXT.md` for domain terminology
- Read `.agents/AGENTS.md` for code style
- Use ponytail for YAGNI enforcement
- Use graphify for knowledge graph updates
- Run `npm test && cargo test && npm run check` after each ticket
- No comments unless non-obvious constraints
- Keep diffs narrow
- Conventional commits
