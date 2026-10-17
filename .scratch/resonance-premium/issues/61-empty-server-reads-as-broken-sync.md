# 61 — an empty server reads as a broken sync, and the phone keeps 161 albums it cannot explain

Type: task
Status: in-progress — items 1–2 landed 2026-10-17; item 3 is the owner's decision; the
server holds music since 2026-10-17, which re-scopes the outstanding device run
Priority: P2
Owner: engineering-senior-developer
Blocked by: -

## Problem

Reported live on 2026-10-16, from the phone, against the development Navidrome:
*"sync is not working — getArtists failed. The requested data was not found. There
is no cover art in the songs, albums, and it shows the old and deleted music albums
as well."*

Three symptoms, **one cause that is not the app**: the server has no playable file.
What the app then does with that is two deliberate behaviours that together produce
a surface nobody can read — a generic error sentence on top of a 161-album library
that no longer exists on the server.

## Measured (2026-10-16, all on the development box)

| Fact | Value |
| --- | --- |
| The music volume | `/var/mnt/storage` (btrfs, `/dev/sda1`) is **mounted**: 224 G, **6.1 M used** |
| The album directory | `Pritam/Yeh Jawaani Hai Deewani/` exists and is **empty** (mtime 19:11 today) |
| Any audio on the machine | a bounded `find /` for `*.flac`/`*.mp3`/`*.m4a`/`*.opus` returns **nothing** outside this repo's test fixtures and the file below |
| The file that emptied it | `~/nm-staging/_incoming/rejected/commons__Sw-ke-ilahi.flac` + `.WHY.txt`: *"Quarantined 2026-10-16 by build-agent after a live import. This file is a 0.81s Swahili pronunciation recording of the word 'ilahi' (Wikimedia Commons, uploader Waithera Were, CC BY-SA 4.0). It was claimed for the playlist row 'Pritam - Ilahi' (expected 228s) because a single-file item skipped the title bar and nothing compared durations. Guards added in the containing commit. Kept for review; never to be imported."* |
| The library being built | `Music/playlists/All Out 10s Hindi.csv` (18 KB) + `Music/playlists/.jobs/`, `~/nm-staging/{_incoming,pending-import,slkdd-downloads}` — an import pipeline's queue, all empty of audio |
| The server's DB | 3 `media_file` rows, **all `missing=1`**; 3 albums; 5 artists |
| `getArtists` | `{"status":"failed",…,"error":{"code":70,"message":"Library not found or empty"}}` |
| `getAlbumList2` | **`ok`**, `albumList2: {}` — an empty *success*, not an error |
| `getGenres` | `ok`, one stale genre `Test` (`songCount 1`) |
| `getCoverArt` for an album the server still knows | **`200 image/webp 69228 B`** |
| `getScanStatus` | `count: 0, folderCount: 0` |
| The phone's cached library (pulled from `~/resonance.sqlite` via `run-as`) | **161 albums / 225 tracks / 149 artists** — Bad Blood, 21, Doo-Wops & Hooligans — from a sync on 2026-08-29 |

So: Navidrome's one album row is itself an artifact of the pipeline's first import
(the bad 0.81 s file was indexed, which is when the artist/album/track rows were
created, and then the file was quarantined). The phone's 161 albums are the ghost of
a library that existed on this server in August.

## Measured again (2026-10-17): the server has music, which moves this ticket's goalposts

The import pipeline landed its first two real files while this ticket was being worked
(`Music/playlists/.jobs/fetch-ledger.json`: `slskd:ezra9:…`, 10:51 and 10:59 IST):

| Fact | Value |
| --- | --- |
| The server's present set | 2 rows, `missing=0`: `Ilahi / Pritam / Yeh Jawaani Hai Deewani` (**229.0 s**) and `Tum Jo Aaye / Pritam / Once Upon A Time In Mumbaai` (**286.4 s**) |
| The files | 48 kHz stereo FLAC (53 MB / 64 MB), each with an embedded `mjpeg` cover stream |
| Navidrome's own log | `Starting selective scan … numTargets=2` → `Finished scanning selected folders`, 06:43 UTC |
| A live call without credentials | `{"status":"failed","error":{"code":10,"message":"missing parameter: 'u'"}}` for `getArtists` **and** `getCoverArt` — every endpoint needs `u/t/s` |
| Consequence for evidence | the credential-free proof of the server's state is `navidrome.db` plus Navidrome's log, not a Subsonic call |
| Code 70 on the real server | **not reproducible any more** — it is a property of an empty library, and this one is not empty |
| What a *successful* sync now does | `reconcile_set`'s guard only refuses a wipe when the complete set is **empty** (ticket 10); with a non-empty set it deletes every local row the server does not report — the phone's other 159 albums / 223 tracks |

The last row is the counter-case this ticket was opened on, and it is now the live one:
**the next successful sync resolves symptom 3 by deleting the ghost library, and the
local play counts go with it** — `play_count` and `last_played_at` are columns on the
deleted `tracks` rows (`db.rs:94-97`, ticket 17), so offline plays recorded on the phone
are lost (server-side scrobbles survive). Whoever runs that sync copies
`resonance.sqlite` (+ `-wal`, `-shm`) off the device first.

## Why the three symptoms follow

1. **"getArtists failed."** Navidrome answers code 70 when there is nothing to list;
   `check_status` (`subsonic_client.rs:1387`) maps 70 to ticket 04's fixed string
   *"The requested data was not found."* and sends the server's own words
   (`Library not found or empty`) to the debug log only. That is **ticket 04's rule
   working exactly as written** ("raw server_msg never in UI", for good reason — the
   server's text can carry internal paths, as ticket 60's did). The defect is that
   the sentence is now *false*: nothing was requested that could not be found. The
   server is saying its library is empty, and the app says something else.
2. **No cover art.** The app asks for art by album id, and 158 of the 161 ids are
   albums the server no longer has; the server serves a healthy 69 KB WebP for the
   ones it does. `Artwork.svelte`'s `handleImageError` then falls back — correct, and
   not a cover-pipeline defect.
3. **Old and deleted albums still shown.** The cache is preserved **on purpose, twice
   over**: `sync_phases` propagates the first phase's error with `?`
   (`sync_engine.rs:454`), so the sync dies at `getArtists` and never reaches
   reconciliation; and even had it completed, `reconcile_set` (ticket 10,
   `sync_engine.rs:56`) refuses to delete local rows when the complete set comes back
   empty. That guard is protecting 225 tracks' play stats from a server that reports
   nothing — it is doing its job. The app simply never says so, which leaves a stale
   library with no explanation on screen.

## Direction (owner decisions, in this order)

1. **Classify this case into its own fixed sentence** — ticket 04's rule stands (no
   server text in the UI). Code 70 from a *collection* endpoint is "this server has
   no <collection> to give me", not "the requested data was not found": a fixed
   client sentence that names an empty library, so the next person does not spend a
   session on the wrong end of it. **Landed 2026-10-17** in
   `subsonic_client.rs::check_artists_status`, which `get_artists` now calls instead
   of `check_status`, and the sentence is
   `getArtists failed: the server reports an empty library. Nothing on this device was changed.`
   The mapping table is untouched for every other code and endpoint (a test asserts
    40 still reads `Wrong username or password.`), the `"<action> failed: …"` shape
   is kept for `offline_outbox`'s classifier, and one test pins the two halves that
   matter by name. Ticket 04 carries a note recording this as a scoped exception to
   its rule, not a change to it.
2. **Say what happened to the local library.** A sync that could not update the
   device should end by stating that nothing local was changed and when the library
   on disk dates from. A 161-album library that is 7 weeks old is legitimate; it is
   only mysterious because the app is silent about it. **Half landed** with item 1 —
   the sentence says nothing on the device was changed, and a vitest case pins it
   whole through `SyncProgressBar`'s failure line. **Still open: the date.** The
   store has `lastSyncedAt` in memory only (`sync-progress.svelte.ts`), while the
   durable value is Rust-side (`sync_state.last_sync_ts`, used for delta decisions),
   so showing "your library is from <date>" needs either that value exposed to the
   webview or the copy to stay vague — and where a staleness indicator belongs (the
   failure alert, or the library header) is a design decision, not a cleanup.
3. **Decide the semantics**: is an empty server a *failed* sync (today) or a
   *completed no-op*? Ticket 10's guard means neither deletes anything, so the only
   difference is the sentence the owner reads. **Open — this is the item that needs
   the owner.**

Practical note for the report, not the code: while the server was empty the app
deliberately did not delete the cache, and *Delete All Data* is the existing deliberate
wipe if the old library should go. With the server populated, a *successful* sync is
itself the wipe for every row the server does not report — ticket 10's guard covers only
the empty set — so the two actions now differ in what the owner is told and in what goes
with the rows (see the measurement above).

## Not this ticket's

Putting music on the server. The `nm-staging` pipeline (the `build-agent`'s) owns
that, and its quarantine note is evidence it is refusing bad imports rather than
importing them. No app change makes an empty server playable.

## Evidence

- **Satisfied (2026-10-17)** — a stub answering `getArtists` with
  `{"status":"failed","error":{"code":70,"message":"Library not found or empty"}}`
  drives the **real** `SubsonicClient::get_artists` over a real runtime
  (`get_artists_over_http_reads_a_navidrome_empty_library_as_an_empty_library`):
  one request, the empty-library sentence, none of the server's words in it.
- **Satisfied (2026-10-17)** — the sentence states the device was left alone, and
  no other code path changed meaning
  (`get_artists_code_70_reads_as_an_empty_library_not_a_missing_entity`,
  `get_artists_other_failures_keep_the_generic_mapping`), with the display boundary
  pinned in
  `SyncProgressBar.test.ts` → *shows the empty-library sentence whole…*.
- **Outstanding, re-scoped (2026-10-17)** — the original item ("one device run:
  syncing against the real *empty* server shows the new sentence on the phone") can no
  longer be run: the real server holds two tracks, so code 70 does not reproduce against
  it, and the classification is pinned by the stub above instead. What the phone run now
  owes is the other half — a **successful** sync against the populated server: the two
  albums with their covers, and the ghost 161 gone. Written and syntax-checked, **not yet
  run** (`/tmp/opencode/verify-library-sync.mjs`: copies the device DB and its WAL
  **before** driving `start_sync` over CDP, polls the on-device counts to the expected
  `albums=2 tracks=2 artists=1`, then screencaps the albums for cover evidence). Blocked
  on the cable — `adb devices` has been empty since 2026-10-17.
