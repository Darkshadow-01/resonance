# Constraints

## Platform Constraints

- **Desktop first**: Linux is the supported target. Android is a development target, not supported (ADR-0009); iOS builds are experimental.
- **SPA mode**: SvelteKit adapter-static with fallback index.html. No SSR.
- **Tauri v2**: Not v1. Specific plugin APIs and capabilities.
- **Single user, multi-server**: No multi-tenant. One local SQLite DB per install, with server-owned rows scoped by `server_id`.

## Security Constraints

- **No secrets in source**: Credentials only in secure storage.
- **No credentials in logs**: Never log serverUrl, username, token, salt.
- **HTTPS policy**: Public hosts over plain HTTP are refused. Loopback/LAN cleartext requires a one-time per-server confirmation; the “Require HTTPS” preference is on by default.
- **Token auth only**: Passwords never persisted after token generation.

## Performance Constraints

- **Startup < 2s**: App should launch quickly.
- **Navigation < 100ms**: Route transitions feel instant.
- **Search < 150ms**: FTS5 queries return fast.
- **Sync progressive**: Emit progress events during sync.

## API Constraints

- **Subsonic protocol**: Must work with Navidrome and compatible servers.
- **No webhooks**: Must poll/delta-sync for changes.
- **Paginated album list**: 500 per batch for getAlbumList2.
- **FTS5 triggers**: Auto-sync on INSERT/UPDATE to FTS tables.

## UI Constraints

- **Dark theme**: #000000 background, album art provides color.
- **Premium feel**: Not a Spotify clone. Unique visual identity.
- **Accessible**: WCAG AA contrast, keyboard navigation, aria labels.
- **Responsive**: Desktop layout plus a phone layout (dock, mobile viewport); mobile remains a development target, not a supported platform.

## Code Constraints

- **No comments**: Unless non-obvious constraints or decisions.
- **No abstractions**: Without 2+ real consumers.
- **No analytics**: Unless explicitly approved.
- **No ML/recommendations**: Unless transparent local logic.

## Tool Constraints

- **Graphify**: Knowledge graph for codebase documentation.
- **Ponytail**: YAGNI-first, minimal code enforcement.
- **UI/UX Pro Max**: Design system generation.
- **RTK**: Token compression for shell commands.
