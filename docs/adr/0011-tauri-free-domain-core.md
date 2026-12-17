# ADR-0011: The domain lives in a Tauri-free crate, and the core never pushes

## Status

Accepted (2026-11-12).

Amends nothing. [ADR-0005](0005-native-rust-audio-core.md) owns the audio engine and is
unchanged; [ADR-0006](0006-android-media-session-service.md) owns the Android session service
and is unchanged. This ADR decides **where the product's behaviour lives** and **what a shell
may expect from it**, which was previously implicit in the file layout and, in three places,
actively misleading.

## Context

The SvelteKit frontend is being replaced by native shells — a desktop GUI and an Android app.
Before that could begin, two things had to be settled, and neither was written down.

**One: the domain was split across two languages.** The engine was already Rust — a Subsonic
client (3,217 lines), a sync engine (4,197), a SQLite store with FTS5 (2,306), the queries
(4,083) — but a large part of the _behaviour_ lived in the TypeScript layer, in files a
rewrite would have deleted:

| TypeScript                         | Lines   | What it owned                                               |
| ---------------------------------- | ------- | ----------------------------------------------------------- |
| `player.svelte.ts`                 | 1,680   | the playback orchestrator                                   |
| `prefs.ts`                         | 372     | preferences and their migration                             |
| `sort.ts`                          | 361     | the sort model                                              |
| `keyboardShortcuts.ts`             | 267     | the keyboard map — a product surface, not an implementation |
| `accent.ts`                        | 194     | the accent system (`DESIGN.md` §9.1)                        |
| `queue_manager.ts`                 | 185     | the queue state machine                                     |
| `playback_errors.ts`               | 145     | the user-facing error taxonomy                              |
| `contrast.ts` / `ambient_color.ts` | 94 / 38 | the ambient wash and its legibility rule                    |

`commands/queue.rs` **persisted** the queue; it did not implement it. `next`, `prev`,
`toggleShuffle`, `toggleRepeat`, `jumpTo` and `moveTrack` lived in TypeScript, in the view
layer. `ambient_color.ts` and `contrast.ts` had **no Rust counterpart at all** — the full-player
ambient wash and the accent system's contrast-derived foreground are rules that would have had
to be written twice, once per shell, and would have drifted.

**Two: the domain was packaged as a Tauri application.** `src-tauri/src` was 95 % Tauri-free
but shipped as the app, so neither native shell could depend on it. The real coupling was
small — 13 lines: five `AppHandle`, four `Manager` (paths), two `Emitter` (events), one
`Error` (the panic hook), and `tauri::http` inside the `stream://` bridge — but the _shape_ of
the coupling was hidden behind 90 `#[tauri::command]` attributes and 149 `State<'_, …>`
injections, 131 of them in `commands/` and 18 in `queries/`.

The failure mode was not a compile error. It was that "delete the frontend" would silently
delete the queue state machine, the ambient colour algorithm, the contrast solver, the accent
system, the preferences migration, the sort model, the error taxonomy and the keyboard map.

## Decision

**The product's behaviour lives in `resonance-core`: a crate with no Tauri in its dependency
graph, no UI types in its public API, and no push channel.**

```
src-tauri/
  core/                    ← resonance-core: the domain. No Tauri, no UI.
    src/{lib,core,db,error,queries,subsonic_client,sync_engine,token,test_helpers}.rs
    src/queries/           ← the read paths
    src/bin/probe.rs       ← the headless proof
    tests/sync_then_list.rs
  src/                     ← resonance: the Tauri shell. The first shell.
    {audio,auth,commands,cover_cache,download_manager,mpris,panic_stats,paths,
     queries,star,stream_protocol,subsonic_source}.rs
```

### The four rules the core keeps

1. **It never names a UI type.** No `Event`, no `Component`, no theme, no Tauri.
2. **It never pushes.** There is no channel and no subscription: a shell reads when it wants
   to, and compares `snapshot().version` to know whether anything changed.
3. **It owns behaviour; a shell owns presentation.** If a shell needs the answer to a question
   the core can answer, the shell asks the core.
4. **It never resolves its own paths.** `CorePaths` in, `Core` out — "where the database
   lives" is XDG on Linux and an app directory on Android, and only the shell knows which.

### Why a pull-only API and not an event bus

- **Shell independence.** A snapshot is plain data: egui holds it in a struct field and copies
  it when the version moves; Compose holds it in a `StateFlow`. An event API would put tokio's
  types into every shell's data path and make the event set a second public protocol both
  shells would have to bind to.
- **Testability.** `assert_eq!(core.snapshot().library.albums, 1)` is a state assertion. An
  event assertion tests _delivery_, which can pass while the state is wrong.
- **Drift.** Events invite a second brain: a shell that reacts accumulates its own state
  machine. A shell that renders a snapshot cannot — there is one way to read the state, so
  there is one place for behaviour to live. A polling core also cannot be desynchronised:
  there is no update to miss.

The one thing a snapshot cannot express is a one-shot notification — "the track ended",
"the engine failed" — because that is not true _now_. Those arrive with playback (3a-4), as a
small enumerated `PlaybackNotice`, not as a bus.

### Why the crate lives under `src-tauri/`

`src-tauri/` is the **Rust workspace root**, not "the Tauri app directory". It already holds
two members that have nothing to do with the desktop UI: `android-context` (a pure JNI crate,
the `unsafe_code = "forbid"` precedent) and `media-session` (a plugin with Kotlin). The core is
a third such member.

- **Workspace ergonomics.** `src-tauri/Cargo.toml` _is_ the workspace root. Moving it to the
  repository root moves `Cargo.lock`, moves `deny.toml`'s effective scope, and changes seven
  CI steps' `working-directory` — churn that buys tidiness, not safety, and it would have made
  this change enormous relative to its risk.
- **Ownership boundaries.** The crate _name_ carries the boundary: a shell depends on
  `resonance_core`. `src-tauri/` is a Tauri CLI convention, not a statement of ownership.
- **FFI and Android.** Everything the Android build touches is under `src-tauri/`: `build.rs`,
  `gen/android/`, the Gradle `project(':…')` paths, the NDK link flags, and the
  `cdylib`/`staticlib` crate types. A second Rust root would put the FFI boundary's paths on
  both sides of the repository.

**What would change this.** If a second Rust root ever appears outside `src-tauri/`, the
root-level workspace becomes worth it. That migration is cheap (a path plus seven CI
`working-directory` lines); moving the root back later is not. That asymmetry is the argument.

### What moved, and what stayed

**Moved (13,970 lines, of which 7,744 are tests):** `error.rs`, `db.rs`, `subsonic_client.rs`,
`sync_engine.rs`, `queries/`, `test_helpers.rs`, and four things that were in the wrong place:
`derive_subsonic_token` (protocol logic, from `commands/token.rs`), `migrate_strip_queue_urls`
(a migration, from `commands/queue.rs`), `replace_playlist_snapshot` and
`refresh_song_count` (playlist writes, from `commands/playlists.rs`), plus `QueuedTrackDto`
(the persisted queue's shape).

**Later core moves (architecture review, 2026-12):** `listening_history.rs` (scrobble
eligibility, retry queue, play-stat reconciliation), `rate_limit.rs` (the persisted brake),
and queue persistence in `queue.rs`; the command modules are thin adapters over them.

**Stayed, as adapters:** `lib.rs` and `commands/**` (the `#[tauri::command]` signatures _are_
the adapter's), `stream_protocol.rs` (a webview HTTP bridge — the core will expose
| `stream_bytes(track_id, range)` | **3a-2b** | **done** — the core owns the fetching; the `stream://` bridge is an adapter now |
`cover_cache.rs`, `download_manager.rs` (take an `AppHandle` for paths), `auth.rs` (the
keychain is a Tauri plugin), `mpris.rs`, `panic_stats.rs`, `audio/**`, `media-session/` and
`android-context/`.

**The app's module paths did not change.** `src-tauri/src/lib.rs` re-exports the core's
modules, so `crate::db::…`, `crate::error::…`, `crate::subsonic_client::…` and
`crate::sync_engine::…` resolve exactly as before. The adapter is a thin layer over the core,
not a fork of it.

### The proof

The extraction is proved **by use**, not by inspection:

- `core/tests/sync_then_list.rs` — a core syncs a library from the mock server and reads it
  back, in a process that has never heard of Tauri. Hermetic: no network, no real server.
- `core/src/bin/probe.rs` — the live counterpart. `cargo run -p resonance-core --bin probe --
albums` connects to a real server, syncs, and prints the albums. It never prints a
  credential: every message leaves through a scrubber, because a Subsonic URL is a signed
  credential.
- `cargo tree -p resonance-core` contains no `tauri` edge. A unit test cannot assert its own
  dependency graph; a CI step can.

### The eval harness split

The harness measured the library read paths _and_ the audio engine, so it could not live in
either crate alone. The library metrics moved to the core (they measure the core's read
paths); the audio metric stayed in the shell (it measures the engine, which has not moved).
The shared format lives in `test_helpers::eval_support`, so both halves print the same
`EVAL {json}` line and `npm run eval` needs no per-metric edit.

## Consequences

- **The test count is a gate.** 677 library test functions before the move; 429 in the shell and
  248 in the core after. A count that moves by one is a lost test.
- **`test_helpers` is compiled always, not under `cfg(test)`.** A dependency is never compiled
  with `cfg(test)`, so the shell's own test build would find the core's `cfg(test)` modules
  empty. The mocks are dead code in a release build and the linker removes them.
- **`Core` is generic over its client.** `SyncApiClient` uses native `async fn`, which is not
  dyn-compatible, so the core cannot hold a trait object without boxing every future. The
  generic lets the tests drive the real façade; 3a-3 changes it again when the client grows
  the capabilities the remaining work needs (downloads, cover art).
- **The workspace root did not move**, so the licence gate, the CI jobs and the release
  pipeline are untouched.

## The keychain, and the licence question that was not a question

3a-2 added the credential store: the trait in the core, the flow on `Core`
(`connect_and_store`, `restore`), and the OS keychain as a platform library
beside the core — `src-tauri/keychain/` (crate `resonance-keychain`).

**The licence worry was wrong, and it is worth writing down why.** The usual
Linux keychain crates are LGPL: `secret-service` is LGPL-3.0, and `keyring`'s
`linux-secret-service` backend used to pull it in. `deny.toml` excludes LGPL
deliberately — _"Bumping the allow list to include LGPL would silently accept
a future crate that offers only LGPL — the exact drift this gate exists to
catch"_ — so the plan was to write the Secret Service protocol directly over
`zbus` rather than adopt copyleft.

**But the graph already answered it.** `keyring` 3.6.3 is MIT OR Apache-2.0,
and its Linux backend is `dbus-secret-service` — a zbus-based _fork_ of the
LGPL `secret-service` crate, which exists precisely so that a keychain client
does not drag library-level copyleft into the graph. Both are in
`deny.toml`'s allow list, and **both were already in the graph**, through the
Tauri plugin the app has always used. So the hand-written D-Bus client was
unnecessary: the licence-clean path already existed, and it is the same path
the app already takes.

**One entry, not two.** The plugin's JavaScript API stores under the product
name with the key prefixed by `tauri-storage_`. The Rust store uses the same
service and account, so:

- the credentials a user saved in the app **are** the credentials a native
  shell finds, and the other way round;
- nothing migrates, and nobody is asked to log in twice.

This is verified against the machine's real Secret Service, and the
interoperability is guarded: `keychain/src/lib.rs`'s
`the_shared_entry_is_the_one_the_webview_writes` reads the frontend's own
key constant and `tauri.conf.json`'s product name, and fails if either moves.
(It is checked by renaming the frontend's key and watching it fail, so it is
not a tautology.)

**What is stored** is unchanged: the token and its salt, never the password.
The blob's shape is the webview's own `StoredServer` shape, byte for byte, so
the two sides read and write the same bytes.

## The byte path, and where the engine has to live

3a-2b moved the fetching into the core: `resonance_core::bytes` owns the
credentialed URL, the SSRF redirect policy, the range request, the buffered
body, and the rule that decides whether a response is the track or the
server's error document.

What stayed behind is the _webview protocol_ — the `stream://` URI's shape,
the validation of its id, and the HTTP response it turns into.
`stream_protocol.rs` is now an adapter over the core, and `subsonic_source.rs`
(the engine's range fetcher) asks the core for bytes.

**Why "is this actually audio?" had to move too.** The rule — a body that is
a Subsonic error envelope is not a track, whatever its status says — was
private to the shell. A native shell would have had to write it again, and
the failure it prevents is the one that cost a phone its whole library: a
server answering `200 application/json` with `{"subsonic-response":{…"error":
{"message":"Internal Server Error: open /music/x.flac: no such file or
directory"}}}` reads as an unsupported codec if nothing checks the body first.
It is now `resonance_core::bytes::audio_response_problem`, with the
classification test beside it.

### The consequence that decides the next move

**The audio engine is already Tauri-free.** `src-tauri/src/audio/` — decode,
dsp, engine, output, resample, mix, source — names no Tauri type; its only
intra-crate dependencies are `subsonic_client` (in the core since 3a-1) and
`subsonic_source`. It uses `tokio::runtime::Handle`, not Tauri's runtime.

So the engine has no reason to be in the shell, and it has no reason _not_
to be in the core — and it has to be somewhere both shells can reach, or
there is no shared playback. **The engine moves next**, and `subsonic_source.rs`
follows it, and `stream_protocol.rs` becomes a pure adapter with no domain
logic at all.

Until then, the byte path is in the core but the _player_ is not: a native
shell can fetch bytes and cannot yet play them without the engine. That is
the gap 3a-2c closes.

## The engine moved, and the address changed with it

3a-2c moved the audio engine into the core. `audio/` — decode, dsp, engine,
output, resample, mix, source — was already Tauri-free: it named no Tauri
type, and its only intra-crate dependencies were `subsonic_client` (in the core
since 3a-1) and `subsonic_source`. It used `tokio::runtime::Handle`, not
Tauri's runtime. Eight thousand six hundred lines that had no business being
in a shell, and which no native shell could have reached.

With it came `subsonic_source.rs` — the `RangeFetcher` implementation — and
the audio fixtures, which every reader of them now shares.

### The engine stopped taking a URL

`Engine::load` took a `stream://localhost/<id>` URL, because that is what the
webview had. A native shell has no such URL: it has an id. So the engine now
takes a **`TrackHandle`** — an id, a bitrate cap and the transcode flag — and
the _shell_ turns whatever its player addresses into one.

The split is where the rules live:

| Rule                                                                       | Where it lives now                | Why                                           |
| -------------------------------------------------------------------------- | --------------------------------- | --------------------------------------------- |
| the `stream://` URI's shape                                                | the shell                         | it is a webview protocol                      |
| the track id's shape (no separators, no traversal, no NUL, a length bound) | **the core** (`TrackHandle::new`) | it is a rule about the server, not about HTTP |
| the bitrate's range                                                        | **the core**                      | same                                          |

The core's `TrackHandle::new` refuses an id the way the cover path refuses a
cover id — the same rule, in the same place, for every shell.

### The tests moved with the code

Reconciled file by file, because "the suite still passes" is not the same
claim as "no test was lost":

```
HEAD  src-tauri/src   679 tests
now   shell + core   693 tests
difference            +14   =  bytes +7  +  credentials +5  +  track +3  −  1
```

The **−1** is the URL-refusal test: the rule moved to the shell, whose
`rejects_hostile_targets_without_touching_the_network` already covered it, so
the coverage is not duplicated — it changed hands. Every other test moved
intact: the engine's 138, the fetcher's 13, the harness's 2, the token
derivation's 6.

### What is left in the shell

`lib.rs` and `commands/` — the `#[tauri::command]` signatures, the
`State` injection, the plugins, the platform integrations — plus
`stream_protocol.rs`, which is now a **pure adapter**: it parses the webview's
URI and turns the core's bytes into an HTTP response. It has no domain logic
left in it.

## The cover path, and what stayed a webview's business

3a-2d moved the cover cache into the core. It was the last piece of the byte
path in the shell, and it was there for exactly one reason: it took a
`tauri::AppHandle` to resolve its directory. Given a path, the rest of it was
already platform-free — the fetch, the LRU index, the eviction, the
`safe_cover_path` rule that keeps a cover id from escaping the directory.

So the core's `CoverCache::new(covers_dir)` takes a directory, and the shell
resolves it in `paths::covers_dir` — the same rule as the database's path, and
for the same reason: XDG on Linux, an app cache directory on Android, and
only the shell knows which.

**Covers are a cache, and the path says so.** They are re-fetchable, so the
directory is the _cache_ directory (clearable by the system), not the data
directory where the database lives. That distinction was already true; it is
now visible in one place.

**What stayed in the shell, and why it is right there:** the `cover://`
protocol handler (a webview cannot fetch `https://` for a cover without
credentials, so the shell serves it), and the _remote artist image_ proxy —
`cover://localhost/remote?url=…` — which fetches a third-party URL out of
server data and so carries its own SSRF validation. That validation is a
property of the proxy, not of the cover cache: a native shell renders an
artist image it fetched itself, and never hands an arbitrary server-supplied
URL to a fetcher that will follow it.

The core's public surface is now the whole product's behaviour:

```
resonance_core
  audio/         decode · dsp · engine · output · resample · mix · source
  bytes.rs       the credentialed URL, the SSRF policy, the range request
  cover_cache.rs the cover cache, given a directory
  core.rs        the Core façade — commands and a snapshot, no push
  credentials.rs the contract, the shape, the flow
  player.rs      the engine, the queue and the rule that moves between tracks
  queue.rs       the queue's rules, as a value
  db.rs · queries/ · subsonic_client.rs · sync_engine.rs · token.rs · track.rs
```

## The write path, and the sink that replaced the event

3a-2e moved the last of the domain out of the shell: the download manager
(2,626 lines), the ratings, the stars, and the credential holder.

**The download manager's progress was the interesting part.** It emitted a
Tauri event — `handle.emit("download-progress", …)` — which is a _push_ from
the core's point of view, and ADR-0011 says the core never pushes. So the
manager now takes a **`ProgressSink`**: a callback, like the sync engine's
`on_progress`. The shell decides what a download report becomes — a Tauri
event, a log line, or nothing. The core reports; the shell announces.

That is the whole shape of the rule, and it was already there: the manager had
a `for_test` constructor that took a sink and no Tauri handle, because a test
could not build a handle. The production constructor was the only Tauri-bound
one. Now neither is.

**The manager's directory is the shell's to choose**, like the cover cache's
and the database's: `paths::downloads_dir` resolves the app's _cache_
directory, and the settings override moves it. That distinction — cache
directory for what is re-fetchable, data directory for what is not — is now in
one place for all three.

**Ratings and stars split the same way.** The rules (`set_rating_inner`,
`star_entity`) are the core's; the `#[tauri::command]` signatures are the
shell's, in `commands/rating.rs` and `commands/star.rs`. The rules no longer
import `AuthState` or `DbState` — they take `&AuthConfig` and a connection —
which is the same shape the sync engine already had.

**The credential holder came too.** `AuthState` is a mutex around the current
credentials: 84 lines, no Tauri, and it is domain state.

The test count moved intact: 48 (downloads) + 9 (ratings) + 7 (stars) + 3
(auth), net **+0**.

## The first native shell, and what it proved

3b-1 built `src-tauri/desktop/` — an **egui** window over the core. It is
the first thing in this repository that is not the webview, and it is the
answer to the question the whole ADR was written for: _is the core actually
enough?_

**It ran.** On the developer's own machine, against the app's own database and
the app's own keychain entry:

- it read the servers from the OS keychain (`resonance_keychain`, the same
  entry the Tauri plugin writes);
- it opened the app's SQLite file — 162 albums, 151 artists, 226 tracks —
  because the shell resolves the same XDG path the app's identifier does;
- it scoped the store to the server it restored, exactly as the webview does;
- it searched through the same FTS5 query;
- and when the server was down, it said so in the core's own words: _"Sync
  failed: Network error: Request timed out"_ — and still showed the library
  it already had.

That last line is the point. A shell that reads the core cannot get the
behaviour wrong, because there is no second copy of the behaviour to get
wrong.

**What it also found, which no test would have:** the developer's library is
split across **two server ids** — 161 albums under
`http://192.168.1.4:4533::darkshadow` and 1 under
`http://localhost:4533::darkshadow` — because the same server was signed in
twice, over the LAN address and over localhost. The app's scoping worked
exactly as designed; it just meant that signing in one way hides the other
way's library. That is a real finding about the product's multi-server
model, and it came out of a native shell rather than out of a test.

**The cost, measured:** egui 0.37 pulls 426 crates into the graph, of which
exactly **one** needed a licence the policy had not seen —
`epaint_default_fonts`, which bundles the Ubuntu face under OFL-1.1 and
Ubuntu-font-1.0. Both are font licences, both permissive, and neither is
copyleft, so `deny.toml` names them explicitly rather than widening the list
quietly. The _default_ feature set was not used: `clipboard-win` (BSL-1.0)
and `error-code` (BSL-1.0) come in with it, and the shell needs neither.

## The queue's rules, and the two orderings the port got wrong

3b-2b moved `queue_manager.ts`'s rules into the core: `core/src/queue.rs`. The
TypeScript was 185 lines and a **state machine in the view layer** — in the
file a rewrite would have deleted. It is now a **value type**: `Queue` holds
the playing order, the order the user chose, the cursor, the shuffle flag, the
repeat mode and the shuffle's seed, and the rules over them are its methods.
The state lives in whichever shell is running; the rules live in one place.

**The TypeScript suite was the specification, and it was ported case for
case** — 38 tests, one per case — so the port could be checked against the
original rather than against an idea of it. Two things came out of that:

- **The port got the ordering wrong twice, and the suite caught both.** The
  TypeScript reads the playing track _before_ it restores the original order
  in `toggleShuffle`, and it compares against the _raw_ cursor in
  `removeFromQueue`. The Rust port read the cursor after the removal — where a
  bounds-checked read can fall off the end of a shorter queue, report "nothing
  playing", and skip the adjustment — and read the playing track _after_ the
  order was restored, so the cursor followed the wrong track back. Both were
  caught by the ported cases, not by reading the code.
- **The naming had to change.** `Queue::next` would promise an iterator the
  queue is not: it has a cursor, a shuffle order and a repeat mode. It is
  `next_track` and `previous_track` now, and `clippy::should_implement_trait`
  is what forced the thinking.

**What the queue does not hold is as important as what it does.** A track is
an id and some text — never a stream URL, because a persisted queue must not
carry a credential, and never ReplayGain tags, because the player reads those
from the track row when it plays.

## The player, and the rule that decides what plays next

3b-2c moved the _player_ into the core: `core/src/player.rs`. Until then the
core could fetch bytes and could not play them, which was the gap the whole
ADR was written around. The player is the engine, the queue, and the rule
that moves from one track to the next — all three in one place, with the
shell on the other side of a lock.

**The shell asks; it does not decide.** `Player::play_album` resolves the
album, fills the queue and starts the first track; `play_next` advances it.
A shell that wanted "the next track" would have to re-implement the queue's
rules, and a rule that lives in two places is a rule that drifts — which is
the exact failure this ADR exists to prevent.

**The state is behind a lock so the window never blocks on the network.**
Loading a track fetches bytes; a window that freezes while it does is a
broken window. The shell's `Playback` (`desktop/src/playback.rs`) is the
whole of the shell's playback knowledge: a command channel to a worker
thread, and an answer channel back. It is about eighty lines, and it
contains no rule at all.

**The end of the queue is not an error.** `play_next` at the end of the queue
stops and says so in its snapshot; only a track that could not be _opened_ is
a failure. A shell that showed "The queue has ended" in the error colour
would be reporting a normal event as a fault.

## The webview drives the queue, and the second implementation is gone

3b-2b did the thing the queue's move was for: **the webview stopped keeping a
queue of its own.**

`queue_manager.ts` — 185 lines of state machine, with 410 lines of tests
beside it — is deleted. The rules live in the core, the Tauri shell holds the
value, and the webview asks:

```
webview  ──queue_next()──▶  shell  ──Queue::advance()──▶  core
   ▲                          │
   └────── QueueOutcome ──────┘
```

**Every command answers with the queue's snapshot**, which is what the webview
renders. That is the ADR's pull rule, in the shape the queue needed: a shell
reads what it wants, when it wants it, and there is exactly one copy of the
rules.

### Three things the shape forced

**The operations are asynchronous; the reads are not.** A command is a round
trip to the shell, so `next()` and `toggleShuffle()` return promises. But the
webview renders `queue`, `currentIndex` and `currentTrack` on every frame, and
making those asynchronous would have made the whole UI async. So the client
keeps the **snapshot** it was last given, and a read after an operation sees
that operation's result. The operations became async; nothing else did.

**A snapshot cannot say "the cursor moved".** The old `next()` returned the
track it advanced to, and `null` at the end of the queue — while the queue at
its last track still has a current track. A caller asking "what plays next?"
has to be able to tell those apart, so the answer is two fields:

```rust
pub struct QueueOutcome {
    pub snapshot: QueueSnapshot,          // what a shell renders
    pub moved_to: Option<QueuedTrack>,    // whether the cursor moved, and to what
}
```

**The rules the webview had copied are now the core's.** The webview's
`peekNextTrack()` re-implemented "what plays next" so the prefetcher could look
ahead without moving the cursor. The core answers that too — `Queue::peek_next`
— and the snapshot carries it, so the prefetcher and the crossfade look at the
track the queue will actually play rather than at a copy of the rule.

### The URL stayed behind, on purpose

The core's queue carries **no stream URL**: a queue that carried one would
carry a credential with it. The webview is what plays the track, so the
webview keeps the resolved URL **beside** the queue, keyed by the track id and
the server it was minted for, and strips it before handing a track to the
shell. The queue's shape stays credential-free; the webview's playback context
stays the webview's.

### The crossfade's hand-off had to move

The crossfade's hand-off checks that the queue still points at the track being
handed over — "a user-initiated track change owns the element now". With the
queue answering over a round trip, that check could run against a stale
cursor, so the cursor now moves **before** the hand-off is scheduled. The
ordering is a little more deliberate than it was, and the browser's
microtask-before-frame ordering is no longer load-bearing.

### Where the rules are proved, and where they are stood in for

The rules live in the core, and they are proved there — 43 tests, the
TypeScript suite ported case for case plus the ones the port needed. The
shell's own path is proved in `src-tauri/tests/live_queue.rs` (10 tests),
which drives the **shell's** methods, so the client is tested against the
thing it talks to.

Two fakes remain, and they are fakes of the _shell_, not of the rules:

- **`src/lib/stores/__tests__/fake_queue.ts`** — the vitest double. vitest
  cannot call Rust, so the player's tests need _a_ queue to drive. It is
  deliberately small, and it is labelled as a double.
- **`tests/e2e/fixtures/shim.ts`** — the e2e's fake shell. The end-to-end
  suite drives the real webview against a stand-in IPC layer, and the queue
  commands are part of that layer now.

Neither is a second implementation of the _product's_ rules: both are the
harness's stand-in for a shell that has the real rules. That is the line the
ADR draws — the behaviour lives in one place, and the test harnesses imitate
the shell.

## The ReplayGain rule, and the native shells' loudness

3a-4 moved the next domain rule out of the view layer: **ReplayGain**.

The rule — which tag the mode picks, and what a missing tag means — lived in
`src/lib/services/replaygain.ts`, in the webview, with thirteen tests beside
it. The _arithmetic_ was already in the core (`dsp::ReplayGainSettings`), so
the core could apply a gain but could not decide one: it took the decision as
an argument, and the argument came from the view layer.

**Which meant the native shells played flat.** The egui shell opened tracks
with `ReplayGainSettings::NONE` — every track at its own level, which is
exactly what a listener with ReplayGain hears as "the loud one is too loud
and the quiet one is too quiet". ADR-0005 calls ReplayGain the axis the
product is measured on; the native shell was not on it.

### The rule is now the core's

```rust
pub fn select_gain(mode: ReplayGainMode, tags: &ReplayGainTags) -> Option<SelectedGain>
```

`ReplayGainMode` is the listener's _preference_ — off, track, album — and
`select_gain` is the _rule_: album mode falls back to the track's tags, a
gain that is not a finite number is no gain, and a peak at or below zero is
no peak. The TypeScript suite was the specification and was ported case for
case, so the rule's tests are the core's now.

**The player applies it.** `Player::open_track` resolves the settings from
the track's own tags and hands them to the engine, and the snapshot reports
the gain that was actually applied — so a shell can say "ReplayGain −10.7 dB"
and mean it.

The proof is in the signal, not in a number: a seeded track 6.02 dB quieter
than its album comes out of the capturing device at **half the amplitude**,
because that is what 6.02 dB is. And on the developer's own library, against
the real Navidrome:

```
playing "Tum Jo Aaye" — 4.4s / 286.4s  [ReplayGain -10.7 dB]
```

which is the track's own tag, read from the local store, applied by the
core's rule. `--replay-gain off` plays it flat.

### The webview asks, and the question carries the id

The webview's own path needs the same decision, for the same two consumers:
the engine (which takes dB and a peak) and the HTML element (which takes a
multiplier). So the webview asks the core — and the question carries the
track's **id**, not its tags:

```rust
#[tauri::command]
pub async fn replay_gain_decision(db, track_id, mode) -> ReplayGainDecisionDto
```

The core reads the track's own row, so the answer is the core's own — a
caller cannot ask about a track with tags that are not the server's. A track
the local store does not know has no tags, and no tags means no gain.

**Two things the shape cost the webview**, and both are worth writing down:

- **The gain has to be settled before the load.** The engine applies the gain
  when it _opens_ a track, so the decision cannot arrive after the load. The
  player's load path waits for it now — one round trip, once per track,
  because the answer is cached against the track and the mode.
- **The request is de-duplicated.** Two callers asking at once must wait for
  the same question: with two requests in flight, the second could land
  after the track it belonged to had been opened, and the gain would be
  applied to the wrong track.

The webview's `selectGain`, `computeGainFactor` and `engineReplayGain` are
gone. What is left in `replaygain.ts` is the client: the shape the audio
controller takes, and the call.

## The failure taxonomy, and what a native shell does with a failure

3a-4's second rule: **why a playback failed, and what to do about it.**

The taxonomy was in `src/lib/services/playback_errors.ts` — seven causes, the
fixed copy for each, and the rule for which of them may be retried — with its
own tests beside it. The native shells had no taxonomy at all: a failure in
the egui shell was a raw `AppError` string. So an outage **skipped the track**
in one shell and **held the queue** in the other, and the listener saw
whichever wording the shell happened to have.

### The rule is now the core's

```rust
pub fn classify(failure: &PlaybackFailure, offline: bool) -> PlaybackCause
```

`PlaybackCause` is the vocabulary; `classify` is the recognition; and
`PlaybackCause::action(context)` is the **policy**: what the player does about
a failure of this cause, given what has already been tried.

| Cause         | Fixed copy                                  | What happens                        |
| ------------- | ------------------------------------------- | ----------------------------------- |
| `Unreachable` | Server unreachable — will retry when online | retry once, then **hold** the queue |
| `Missing`     | Track unavailable on server                 | skip                                |
| `Reauth`      | Sign-in expired — sign in again             | skip, and hand off to sign-in       |
| `Permission`  | Not allowed on this server                  | skip                                |
| `Unsupported` | This format isn't supported                 | try a server transcode, then skip   |
| `Transient`   | Network hiccup — skipped for now            | retry once, then skip               |
| `Unknown`     | Could not play this track                   | retry once, then skip               |

The copy is **fixed per cause**, never composed from the failure's text: a
server string is attacker-controllable over plain HTTP, and it must not reach
a user-facing surface. The TypeScript suite was the specification and was
ported case for case, so the rule's tests are the core's now.

**The player applies the policy.** `Player::play_current` classifies a
failure and acts on it — retry once, try a transcode, hold the queue, or skip
the track — so the native shells now behave like the webview instead of each
inventing a failure path. The snapshot reports the cause and the fixed copy,
and never the failure's own text.

### The webview asks, and applies

The webview's own failures arrive as the media element's codes and the
plugin's strings, so it asks the core:

```rust
#[tauri::command]
pub fn classify_playback_failure(failure, offline, retried, transcoded) -> PlaybackDecision
```

The question carries the **offline** flag and what has already been tried,
because only the webview knows them — the core is not the browser. The answer
is the whole decision: the cause, the action, and the copy. The webview
applies it — the toast, the retry, the skip — but it does not decide.

**Two things fell out of that.** The webview's `RETRYABLE` map and its
`canTranscode` check are gone: the core's decision accounts for both (a
transcode retry needs a server, and offline there is nobody to transcode for
us). And the webview's tests now _state_ the core's decision rather than
re-deriving it — what is under test in the webview is its **reaction**, and
the classification is the core's.

### The finding: the byte layer was flattening two different failures

The first run of this against the developer's own server, with the server
stopped, said **"This format isn't supported"** — and skipped the track.

The cause was not in the taxonomy. It was one layer down: `ByteError` had
**two** variants for every failure that was not an authentication problem, so
a `404` (the track is gone) and a refused connection (the server is gone)
arrived as the same `Unavailable` error, and the policy — which is only as
good as the signal it is given — read every fetch failure as a format
problem.

That is the failure this whole ADR exists to prevent, in miniature: a rule
that looks right and is fed the wrong thing. So the byte layer now keeps the
status:

```rust
pub enum ByteError {
    Unauthorized,   // 401
    Forbidden,      // 403
    NotFound,       // 404
    Unavailable,    // the server could not be reached
    TooLarge,
}
```

**And the difference is the difference between losing a queue and keeping
one.** A track that is gone should be skipped; a server that is gone should
hold the queue where it is, because the listener will want it back. The
engine's error kind is now classified directly — `classify_engine_error` —
rather than through a flattened string, so the `404` and the refused
connection stay apart all the way to the policy.

On the developer's own machine, with the server stopped:

```
playback failed: Server unreachable — will retry when online
```

and the queue is still there.

## The proof: the audio, not a frame count

Two hermetic integration tests, and they are the reason the claim can be made
in CI at all:

| Test                                  | What it proves                                                                                                                                                 |
| ------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `core/tests/engine_plays_a_track.rs`  | the engine fetches over a real socket with real `Range` semantics, decodes, resamples 44.1 kHz → 48 kHz, mixes mono → stereo and hands the samples to a device |
| `core/tests/player_plays_an_album.rs` | the whole path a shell's Play button walks: the library's tracks, the queue, the engine, the device                                                            |

**The assertion is about the audio.** A loopback server serves a sine wave as
a WAV; a capturing output keeps what it heard; and the test measures the
captured signal's frequency from its zero crossings. 440 Hz in is 440 Hz out,
to within 0.03 % — the measured value was 440.13 Hz, and the peak survived at
exactly 0.5000, so the resampler and the mixer are genuinely on the path.

A test that only checked "the position moved" would pass if the engine
produced a thousand hertz buzz. This one would not.

**The fixtures live in the core's `test_helpers`**, next to the other mocks,
so a shell's test can use them too: `audio_mocks::StreamServer` (a loopback
HTTP server with real `Range` semantics), `audio_mocks::sine_wav`, and
`audio_mocks::CapturingOutput` (an `AudioOutput` that keeps what it hears
instead of playing it — it pulls from the producer in periods on its own
thread, exactly as a card's callback does, so the ring, the decoder and the
resampler are all on the path; only the speaker is missing).

## The live proof, and the mode that made it repeatable

The egui shell renders the library and the tests prove the playback; neither
is the same as _the shell plays_. So the shell got a **windowless mode**:

```
cargo run -p resonance-desktop --play --seconds 12
```

It signs in to the stored server, syncs, lists the library, and sends
**the same `Command::PlayAlbum` the window's Play button sends** — the same
`Playback`, the same core, the same queue. Then it prints what is playing as
it plays.

Against the developer's own Navidrome, on the developer's own machine:

```
server: http://localhost:4533
library: 2 albums
  Once Upon A Time In Mumbaai  —  Pritam
  Yeh Jawaani Hai Deewani (Original Motion Picture Soundtrack)  —  Pritam
scope: http://localhost:4533::darkshadow
album 3TZaUTWtQ1SmtzrNkGc0YH has 1 tracks
playing "Tum Jo Aaye" — 0.0s / 286.4s
playing "Tum Jo Aaye" — 0.2s / 286.4s
...
playing "Tum Jo Aaye" — 11.0s / 286.4s
```

and PipeWire reported the audio was real:

```
Sink Input #116
        Corked: no
        application.name = "PipeWire ALSA [resonance-desktop]"
Sink #55
        State: RUNNING
```

**The mode found its own bug on the first run**, which is the argument for
having it: `--play --seconds 10` parsed `--seconds` as the album id, because
the album id is the argument after `--play` and the parser did not know that
a flag can follow. The parser now takes the next argument only when it is
not a flag. A bug that a human would have found by clicking would have been
found by a script instead.

**A shell you cannot drive from a script is a shell you cannot smoke-test**,
and a native shell that nobody can drive is a native shell nobody will
believe.

## What the native shells found, which no test would have

Three findings, all of them about the developer's own machine, and all of them
the kind that only a running shell surfaces:

- **The library is split across two server ids** — 161 albums under
  `http://192.168.1.4:4533::darkshadow` and 2 under
  `http://localhost:4533::darkshadow` — because the same server was signed in
  twice, over the LAN address and over localhost. The scoping worked exactly
  as designed; signing in one way simply hides the other way's library.
- **Navidrome runs in the `navidrome` container** and has to be started by
  hand: `podman start navidrome`. The Docker socket is not writable without
  `sudo`, so the shell's own live proof depends on a container that is not
  part of the app.
- **The egui shell cannot open a Wayland surface on this machine.** KWin logs
  _"Failed to allocate a graphics buffer for a swapchain"_ and the window
  never appears, so the shell runs on XWayland's X11 display — where it
  renders, and where a synthetic click cannot reach it: winit's X11 backend
  listens only to XI2 events, and XTEST's synthetic events never become XI2
  events. That is why the windowless mode exists rather than a click test.

## The shell-free gate got stricter

`scripts/check-core-is-shell-free.sh` now resolves its own location, so it
runs the same from the repository root, from `src-tauri/`, or from CI — and
each of its three gates carries a **self-check that fails if the gate itself
is broken**. The channel gate's self-check used to look for a channel in the
Tauri shell, which does not have one (it uses Tauri's own events); it now
matches a fixture, so the pattern is known to be live rather than known to
find nothing.

## Not decided here

| Deferred                                                                                  | Ticket    | Why it is safe to defer                                                                                                              |
| ----------------------------------------------------------------------------------------- | --------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `Arc<dyn SyncApiClient>` and the client's extra capabilities                              | 3a-3      | one implementation until the client needs more                                                                                       |
| The `CredentialStore` trait                                                               | **3a-2**  | **done** — the core owns the trait and the flow; the platform owns the implementation                                                |
| `stream_bytes(track_id, range)`                                                           | **3a-2b** | **done** — the core owns the fetching; the `stream://` bridge is an adapter now                                                      |
| The `PlaybackNotice` enum                                                                 | 3a-4      | no one-shot semantics exist yet — the player polls, and the shell polls it                                                           |
| The webview's `player.svelte.ts` (1,680 lines)                                            | 3a-4      | the rules are in the core's `player.rs`; what is left is the webview's own <audio> element, its scrobbling and its gapless handshake |
| The sort boundary (`queries/sort.rs` in Rust vs `sort.ts` + `sortPrefs.ts` in TypeScript) | 3a-3      | two sort implementations exist on both sides; the line between them must be drawn deliberately, not by whichever file moves first    |
| The GUI stack (egui or iced)                                                              | 3b        | the core's API is settled, so the choice is a local decision and a cheap one to revisit                                              |
