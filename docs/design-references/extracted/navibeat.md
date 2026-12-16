# extracted — NaviBeat (Apple ×5 + CarPlay, Linux, Windows, Android beta)

## 1. Identity

The feature-maximal Navidrome client: a paid native player (USD 5.99 universal on Apple), with a
separate free Linux build, a separate Windows build and an Android build in closed beta. No
backend, no analytics, twelve languages. In the set as the **inventory to beat**, and as the
source of three patterns that are design decisions rather than features: the accent system, the
per-area diagnostics consent model, and "document the limit".

Feature-level recon (in our own words): `replica/navibeat.md`.

## 2. Coverage

Observed, not censused: the public feature page, the Linux repository README and install matrix,
and the Navidrome directory listing. No logged-in captures of the player were available, so the
player-internal claims below come from the product's own descriptions.

## 3. Palette

- Dark-first; the shipped default accent is **amber**, with six presets, a picker and hex entry.
- The accent drives a **foreground that flips black/white automatically** and a gradient that
  follows the choice. _(Approximate — read from public screenshots, not a computed-style census.)_
- No palette values are copied into Resonance. The pattern is: **one chosen accent, and a
  foreground derived from it rather than hard-coded**, which is exactly the rule `DESIGN.md` §9
  (accent system) specifies and which `src/lib/utils/contrast.ts` can check.

## 4. Typography

Not extractable from public sources at a useful fidelity, and not needed: NaviBeat is a native
Swift/Kotlin UI with platform type, while Resonance's type system comes from `DESIGN.md` §3
(Instrument Serif / DM Sans / JetBrains Mono) and from set A's measurements, which stand.

What the reference does contribute is a **legibility posture**: technical metadata (codec,
bitrate) is shown in a small monospace-feeling readout, and the row/header surfaces carry an
explicit badge for explicit content.

## 5. Shape

Not measured. The one shape fact worth recording is structural: the **quality badge is itself a
component with a switch** — it can be turned off entirely, and the time readout next to it toggles
between remaining and total. Those are two small controls that a "clean" player is often missing.

## 6. Layout

- Home: featured-album hero, then quick-play actions (shuffle mix / random album / favourites /
  random artist), then shelves (Most Played, "Made for You", On This Day, Because You Listened,
  Replay, Discover Mix, Your Mixes, Last.fm).
- **Multi-library** filtering (All / one / a subset), filtered on the server.
- Library sections include **Directories** (folder browse) and genres as a **tag-built tree**.
- Artists: **discography grouped by release type**, with correct same-year ordering.
- **Classical**: works group their movements **without MOVEMENT tags**, recovering the parent work
  from titles/tags.

## 7. Components observed

- **Accent picker** — six presets + free picker + hex, with the derived foreground.
- **Diagnostics off by default**, with a **switch per area** (Playback, Downloads, Artwork,
  Scrobbling, Watch, Server, Library) plus "record everything", and server address + username
  **redacted before export**. This is a consent UI, not a log viewer.
- **Library Doctor** — a review-then-write flow where **every write can be undone** from a write
  history.
- **Queue handoff** between devices through the server's play queue ("continue on this device",
  and the other device pauses itself).
- Quality ladder + **honest "what is actually playing" badge** (switchable off).
- **Listening stats**: 24-hour clock, weekday heatmap, top artists/albums/songs with a
  week/month/year switcher.

## 8. Motion

Not measured. The public inventory describes it as calm; there is no published motion vocabulary
of the kind MD Vinyl's compiled animators expose. Nothing borrowed from here for motion — the
motion reference in this set is MD Vinyl (Android).

## 9. Accessibility signals

No published audit. The App Store listing claims a dark interface, not relying on colour alone, and
sufficient contrast. Treat as a **claim, not evidence**: Resonance's contrast work is measured in
this repo.

## 10. Borrow for Resonance

**Take (as patterns, not features):**

- **The accent system** — presets + picker + hex, with the foreground **derived and
  contrast-checked** rather than hard-coded. Amber stays the shipped default. → `DESIGN.md` §9,
  shipped as its own slice.
- **Per-area diagnostics consent, off by default**, with redaction before export. → already our
  posture (no telemetry); the model applies to any future local diagnostics surface.
- **The honest quality badge** — state the codec/bitrate actually playing, including when the
  server transcoded, and let it be switched off. → `DESIGN.md` §9 (copy honesty).
- **Undo-first for any write-back** — the idea behind Library Doctor is that a mutation is
  reviewable and reversible. → directly relevant if library-editing features are ever added.
- **Continue-where-you-left-off** (resume partway or start over) and **playback speed**.

**Skip:** Rockbox sync, the `--tui` client, Library Doctor write-back, CarPlay/Duo equivalents,
12 languages (we ship 2–3), server-side generated mixes (a plugin we would have to maintain).

**Do not copy:** the frosted-glass treatment as a _shell_ material. It is the same class of
decision as MD Vinyl's blur, and this repo answers it the same way — ADR-0008 bounds glass to
overlay surfaces with a measured envelope instead of adopting a look wholesale.

## 11. Evidence pointers

`replica/navibeat.md` (sources table: navibeat.app/features · github.com/nenadjokic/navibeat-linux ·
navidrome.org/apps · github.com/nenadjokic/navibeat-mixes). Accent/gradient and diagnostics
behaviour: the feature page's own descriptions. No captures committed.
