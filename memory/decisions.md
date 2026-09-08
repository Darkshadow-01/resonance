# Durable Decisions

## [D001] Single Mutex<Connection> for SQLite

Status: active
Date: 2025-01-01

Decision: Use a single `Mutex<Connection>` for all SQLite access via Tauri state.
Context: Multiple connections add complexity without benefit for a single-user desktop app.
Consequences: All DB operations serialize on one lock. Simple, correct, sufficient for Phase 1.
Affected areas: src-tauri/src/db.rs, all query/star/sync modules
Source: docs/memory.md

## [D002] Audio playback via HTML5 Audio element (not rodio)

Status: active
Date: 2025-01-01

Decision: Frontend PlayerStore manages its own HTMLAudioElement for playback. Rust rodio AudioEngine exists but is not used in the active playback path.
Context: Tauri webview provides native HTML5 Audio. Rodio was explored for gapless but adds complexity.
Consequences: Playback is web-native, no Rust audio decode in current path. rodio code remains for potential future use.
Affected areas: src/lib/stores/player.svelte.ts, src-tauri/src/audio_engine.rs
Source: Implementation inspection

## [D003] QueuedTrack type for queue management

Status: active
Date: 2025-01-01

Decision: QueueManager works with QueuedTrack[] (not TrackRow[]). PlayerStore maps TrackRow -> QueuedTrack before handoff.
Context: QueueManager should be pure state machine, not coupled to DB row types.
Consequences: Clean separation. QueueManager testable without DOM or IPC mocking.
Affected areas: src/lib/stores/queue_manager.ts, src/lib/stores/player.svelte.ts
Source: docs/memory.md

## [D004] Fisher-Yates shuffle

Status: active
Date: 2025-01-01

Decision: Use Fisher-Yates algorithm for shuffle. Preserves current track at queue start.
Context: Correct unbiased shuffle with O(n) complexity.
Consequences: Shuffle behavior is deterministic and fair.
Affected areas: src/lib/stores/queue_manager.ts
Source: docs/memory.md

## [D005] Subsonic token auth (MD5)

Status: active
Date: 2025-01-01

Decision: Use MD5(token = md5(password + salt)) for Subsonic auth. Password never persisted after token generation.
Context: Standard Subsonic auth protocol. Tokens stored via tauri-plugin-secure-storage.
Consequences: Credentials protected at rest. TLS required for transport security.
Affected areas: src/lib/services/auth.ts, src-tauri/src/subsonic_client.rs
Source: docs/memory.md

## [D006] Cover art via centralized helper

Status: active
Date: 2025-01-01

Decision: getCoverArtUrl(auth, coverArt, size) in coverart.ts is the single source for cover art URLs.
Context: Avoids scattered URL construction. Auth passed as parameter, not global import.
Consequences: All cover art requests go through one function. Easy to change URL strategy.
Affected areas: src/lib/services/coverart.ts
Source: docs/memory.md

## [D007] Sidebar navigation for desktop

Status: active
Date: 2025-01-01

Decision: Left sidebar navigation (not bottom tabs) for desktop layout.
Context: Desktop-first. Mobile layout deferred to Phase 2.
Consequences: Consistent desktop UX. Will need responsive redesign for mobile.
Affected areas: src/lib/components/Common/Sidebar.svelte, src/routes/+layout.svelte
Source: docs/memory.md

## [D008] Lucide icons

Status: active
Date: 2025-01-01

Decision: Use @lucide/svelte for all icons. Svelte 5 compatible, ISC license.
Context: Consistent icon set, lightweight, tree-shakeable.
Consequences: All UI icons from one library. No icon framework needed.
Affected areas: All .svelte components
Source: docs/memory.md

## [D009] FTS5 for search

Status: active
Date: 2025-01-01

Decision: SQLite FTS5 with content sync triggers for search. Auto-sync triggers update FTS tables on INSERT/UPDATE.
Context: Fast full-text search without external dependencies.
Consequences: Search is local, instant, no network required. Triggers add minor write overhead.
Affected areas: src-tauri/src/db.rs, src-tauri/src/queries.rs
Source: docs/memory.md

## [D010] Playlists from local DB

Status: active
Date: 2025-01-01

Decision: Playlists fetched from local SQLite (populated during sync via getPlaylists/getPlaylist Subsonic endpoints).
Context: Local-first approach. Playlists are read from DB, not live from server.
Consequences: Playlist data may be stale until next sync. No real-time playlist editing.
Affected areas: src-tauri/src/queries.rs, src-tauri/src/sync_engine.rs
Source: docs/memory.md

## [D011] Ponytail for minimal code enforcement

Status: active
Date: 2025-09-06

Decision: Install ponytail as OpenCode plugin. YAGNI-first, minimal code ruleset.
Context: Prevent over-engineering. Enforce "code you never wrote" principle.
Consequences: All code changes filtered through 7-rung YAGNI ladder. ~54% avg LOC reduction.
Affected areas: opencode.json, all future code changes
Source: Tool installation

## [D012] UI/UX Pro Max for design intelligence

Status: active
Date: 2025-09-06

Decision: Install ui-ux-pro-max-skill for design system generation and UI/UX guidance.
Context: Premium UI requires consistent design language. Skill provides 192 reasoning rules, 79 styles.
Consequences: UI work auto-triggers design system generation. Svelte stack guidelines available.
Affected areas: .opencode/skills/ui-ux-pro-max/, all UI components
Source: Tool installation

## [D013] RTK for token compression

Status: active
Date: 2025-09-06

Decision: Install rtk as CLI proxy for shell command output compression. OpenCode plugin installed.
Context: Reduce LLM token consumption by 60-90% on common dev commands.
Consequences: Shell commands auto-rewritten to rtk equivalents. Lower cost, faster responses.
Affected areas: ~/.config/opencode/plugins/rtk.ts, all shell commands
Source: Tool installation
