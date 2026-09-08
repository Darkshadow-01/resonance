# Research: Subsonic API Scrobbling, Lyrics, and ReplayGain

**Date:** 2026-09-06  
**Purpose:** Technical research for Resonance desktop Subsonic client implementation  
**Primary Sources:** Subsonic API docs, OpenSubsonic spec, Navidrome docs, Last.fm API docs, Hydrogenaudio ReplayGain spec

---

## Table of Contents

1. [Scrobbling](#scrobbling)
2. [Lyrics (OpenSubsonic)](#lyrics-opensubsonic)
3. [ReplayGain](#replaygain)
4. [Implementation Recommendations](#implementation-recommendations)

---

## Scrobbling

### 1. The Subsonic `scrobble` Endpoint

**Endpoint:** `http://your-server/rest/scrobble` (Since Subsonic API 1.5.0)

**Parameters:**

| Parameter    | Required | Default | Description                                                                                        |
| ------------ | -------- | ------- | -------------------------------------------------------------------------------------------------- |
| `id`         | Yes      |         | A string which uniquely identifies the file to scrobble. Multiple `id` params allowed since 1.8.0. |
| `time`       | No       |         | (Since 1.8.0) The time (in milliseconds since 1 Jan 1970) at which the song was listened to.       |
| `submission` | No       | `true`  | Whether this is a "submission" or a "now playing" notification.                                    |

**What it does:**

- "Scrobbles" the media files on Last.fm if the user has configured Last.fm credentials on the server
- Updates play count and last played timestamp (since 1.11.0)
- Makes media files appear in "Now playing" page and `getNowPlaying` response (since 1.11.0)
- Returns an empty `<subsonic-response>` element on success

**Source:** [Subsonic API Docs](https://www.subsonic.org/pages/api.jsp#scrobble), [OpenSubsonic scrobble endpoint](https://opensubsonic.netlify.app/docs/endpoints/scrobble/)

### 2. When to Submit Scrobbles

**Last.fm Standard (the authoritative rule):**

A track should only be scrobbled when ALL of the following conditions are met:

1. The track must be **longer than 30 seconds**
2. The track has been played for **at least half its duration, OR for 4 minutes** (whichever occurs first)

> "As soon as these conditions have been met, the scrobble request may be sent at any time. It is often most convenient to send a scrobble request when a track has finished playing." — [Last.fm Scrobbling API](https://www.last.fm/api/scrobbling)

**ListenBrainz follows the same rules.** From Navidrome's implementation discussion:

> "The standards for a scrobble to be valid are 50% of the track or 4-minute playback of the track, whichever comes first. It's not _scrobble instantly after a track is clicked on_." — [Navidrome Issue #18](https://github.com/navidrome/navidrome/issues/18)

**Subsonic API does NOT specify when to call `scrobble`.** The API docs only say:

> "Registers the local playback of one or more media files. Typically used when playing media that is cached on the client."

This ambiguity means **the client must implement the timing logic itself**, following Last.fm/ListenBrainz standards.

**Two-phase pattern (recommended):**

1. **Now Playing notification** (`submission=false`): Send when playback starts (or very early). This populates the user's "Now Playing" status. Do NOT retry on failure.
2. **Scrobble submission** (`submission=true`): Send when the threshold is met (50% or 4 min, whichever first). This is the permanent record.

**OpenSubsonic `playbackReport` extension (alternative):**

The newer `playbackReport` extension (being implemented in Navidrome PR [#5442](https://github.com/navidrome/navidrome/pull/5442)) moves scrobble timing to the server:

- Client reports playback state: `starting`, `playing`, `paused`, `stopped`
- Server auto-scrobbles on `stopped` if `positionMs >= min(duration * 50%, 240000ms)`
- Removes timing burden from client entirely
- Endpoint: `reportPlayback.view` with params `mediaId`, `mediaType`, `positionMs`, `state`, `playbackRate`

**Source:** [Last.fm Scrobbling API](https://www.last.fm/api/scrobbling), [Navidrome PR #5442](https://github.com/navidrome/navidrome/pull/5442)

### 3. How Navidrome Handles Scrobbling to Last.fm/ListenBrainz

**Architecture:**

Navidrome uses a `PlayTracker` service (singleton) with a `bufferedScrobbler` wrapper:

1. **PlayTracker** (`core/scrobbler/play_tracker.go`):
   - Maintains in-memory cache of now-playing tracks
   - Dispatches "Now Playing" updates to all authorized scrobblers
   - Dispatches scrobble submissions to all authorized scrobblers
   - Increments play counts in local database (track, album, artist)

2. **Buffered Scrobbler** (`core/scrobbler/buffered_scrobbler.go`):
   - Persists scrobbles to a `scrobble_buffer` table BEFORE attempting to send
   - Background worker processes queue with exponential backoff (5s to 4 min)
   - Ensures no play history is lost during network outages
   - Retries on transient failures (e.g., HTTP 500/503 from ListenBrainz)

3. **Built-in Adapters:**
   - **Last.fm:** Uses token-based auth flow, sends `track.updateNowPlaying` and `track.scrobble`
   - **ListenBrainz:** Submits JSON payloads with MusicBrainz IDs (MBIDs), identifies HTTP 500/503 as `ErrRetryLater`

4. **Plugin System:** Additional scrobblers via WASM plugins (e.g., for Maloja, Libre.fm)

**Key behaviors:**

- Tracks with unknown artist (`consts.UnknownArtist`) are skipped for external scrobbling
- Each player has a `ScrobbleEnabled` toggle
- External scrobbling can be completely disabled per-user
- Navidrome v0.59.0+ tracks scrobble history natively

**Source:** [Navidrome Scrobbling Docs](https://www.navidrome.org/docs/usage/features/scrobbling/), [Navidrome Source Code](https://github.com/navidrome/navidrome/blob/220019a9/core/scrobbler/play_tracker.go), [DeepWiki Analysis](https://deepwiki.com/navidrome/navidrome/9.2-scrobbling-and-play-tracking)

### 4. Rate Limits and Best Practices

**Last.fm Rate Limits:**

- Batch requests: Up to **50 scrobbles per request**
- "Be reasonable in your usage of the API" — accounts may be suspended for excessive calls
- No specific per-second limit published, but "several calls per second" is flagged as excessive

**Last.fm Best Practices:**

- Cache failed scrobbles locally (persist across client restarts)
- Send cached scrobbles in chronological order before new ones
- Batch multiple scrobbles when possible (up to 50)
- Do not retry "Now Playing" failures (they're non-critical)
- Submit with the original track start timestamp (not submission time) for accuracy

**ListenBrainz Best Practices:**

- Same scrobble rules as Last.fm (50% or 4 min)
- Identifies HTTP 500/503 as temporary failures worth retrying
- Other failures treated as unrecoverable

**Subsonic Server Best Practices:**

- The `time` parameter should be the track start timestamp (milliseconds since epoch)
- If server supports `playbackReport`, prefer it for accurate server-side scrobbling
- Server may buffer/retry internally (Navidrome does this)

**Source:** [Last.fm API Intro](https://www.last.fm/api/intro), [Last.fm Scrobbling](https://www.last.fm/api/scrobbling), [Last.fm Submissions Protocol](https://www.last.fm/api/submissions)

---

## Lyrics (OpenSubsonic)

### 1. The `getLyricsBySongId` Endpoint

**Endpoint:** `http://your-server/rest/getLyricsBySongId` (OpenSubsonic extension: `songLyrics`)

**Parameters:**

| Parameter  | Required | Default | Description                                                                                                                                 |
| ---------- | -------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `id`       | Yes      |         | The track ID.                                                                                                                               |
| `enhanced` | No       | `false` | When `true`, includes `cueLine` arrays, word-level timing, non-main `kind` tracks (translations, pronunciations). Added in `songLyrics` v2. |

**Response Structure:**

```json
{
  "subsonic-response": {
    "status": "ok",
    "lyricsList": {
      "structuredLyrics": [
        {
          "displayArtist": "Muse",
          "displayTitle": "Hysteria",
          "lang": "eng",
          "offset": -100,
          "synced": true,
          "line": [
            { "start": 0, "value": "It's bugging me" },
            { "start": 2000, "value": "Grating me" },
            { "start": 3001, "value": "And twisting me around..." }
          ]
        }
      ]
    }
  }
}
```

**Fields of `structuredLyrics`:**

| Field           | Type             | Description                                                         |
| --------------- | ---------------- | ------------------------------------------------------------------- |
| `lang`          | string           | Language code (ISO 639). `und` or `xxx` if unknown.                 |
| `synced`        | boolean          | `true` if lyrics have timing data, `false` for plain text.          |
| `line`          | Array of line    | Ordered by `start` time (synced) or appearance (unsynced).          |
| `displayArtist` | string           | Artist name to display.                                             |
| `displayTitle`  | string           | Title to display.                                                   |
| `offset`        | number           | Global offset in milliseconds. Positive = sooner, negative = later. |
| `kind`          | string           | (v2 only) `main`, `translation`, or `pronunciation`.                |
| `agents`        | Array of agent   | (v2 only) Attribution metadata for multi-vocal tracks.              |
| `cueLine`       | Array of cueLine | (v2 only) Word/syllable-level timing. Only when `synced=true`.      |

**Fields of `line`:**

| Field   | Type   | Description                                                                 |
| ------- | ------ | --------------------------------------------------------------------------- |
| `value` | string | The actual text of this line.                                               |
| `start` | number | Start time in milliseconds (relative to track start). Omitted for unsynced. |

**Source:** [OpenSubsonic getLyricsBySongId](https://opensubsonic.netlify.app/docs/endpoints/getlyricsbysongid/), [OpenSubsonic structuredLyrics](https://opensubsonic.netlify.app/docs/responses/structuredlyrics/), [songLyrics Extension](https://opensubsonic.netlify.app/docs/extensions/songlyrics/)

### 2. Synced vs. Unsynced Lyrics

**Unsynced Lyrics (`synced: false`):**

- Plain text lyrics without timing information
- `line` array contains only `value` (no `start` field)
- Displayed as a static block (scrolling manually or showing all at once)
- Use case: When embedded lyrics are just plain text (e.g., USLT tag in ID3)

**Synced Lyrics (`synced: true`):**

- Each `line` has a `start` timestamp in milliseconds
- Lines are ordered by start time
- Player scrolls/highlights lines in time with playback
- Use case: Embedded SYLT tags, LRC files, server-side lyric databases

**Key distinction:** The `synced` boolean determines whether the client should attempt time-based display.

**Source:** [OpenSubsonic structuredLyrics](https://opensubsonic.netlify.app/docs/responses/structuredlyrics/), [OpenSubsonic line response](https://opensubsonic.netlify.app/docs/responses/line/)

### 3. Synced Lyrics Format

**The OpenSubsonic API does NOT use LRC format internally.** It uses its own JSON/XML structured format:

```json
{
  "start": 2000, // milliseconds from track start
  "value": "Grating me"
}
```

**However, the server may source lyrics from:**

- **Embedded SYLT/USLT ID3 tags** (converted to structured format)
- **LRC files** (parsed and converted)
- **External lyric databases** (Musixmatch, NetEase, etc.)

**LRC Format Reference** (for understanding the source):

LRC is a plain text format with timestamps in `[mm:ss.xx]` format:

```
[00:12.34]First synced line
[00:18.91]Second synced line
```

Enhanced LRC adds per-word timestamps with `<mm:ss.xx>`:

```
[00:12.50]<00:12.50>When <00:12.90>the <00:13.20>night <00:13.60>has <00:14.00>come
```

**OpenSubsonic v2 Enhanced Lyrics** (`enhanced=true`):

For karaoke/word-level timing, v2 adds `cueLine`:

```json
{
  "index": 0,
  "start": 2747,
  "end": 6214,
  "value": "눈을 뜬 순간",
  "cue": [
    { "start": 2747, "end": 3018, "value": "눈", "byteStart": 0, "byteEnd": 3 },
    { "start": 3018, "end": 3179, "value": "을", "byteStart": 3, "byteEnd": 5 }
  ]
}
```

**Source:** [OpenSubsonic structuredLyrics](https://opensubsonic.netlify.app/docs/responses/structuredlyrics/), [LRC Format - Wikipedia](<https://en.wikipedia.org/wiki/LRC_(file_format)>), [OpenSubsonic songLyrics v2](https://github.com/opensubsonic/open-subsonic-api/discussions/213)

### 4. Displaying Lyrics in a Desktop Music Player

**Recommended approach:**

1. **Fetch lyrics on track load:**

   ```typescript
   const lyrics = await client.getLyricsBySongId(trackId);
   const structuredLyrics = lyrics.lyricsList.structuredLyrics;
   ```

2. **Select the best lyric entry:**
   - Prefer `synced: true` entries
   - Prefer `lang` matching user's language preference
   - Fall back to `synced: false` if no synced lyrics available
   - Multiple entries may exist for same language (different sources)

3. **Display logic:**
   - **Synced lyrics:** Use a scrollable container. Highlight the current line based on playback position. Apply `offset` adjustment. Use `start` timestamps to determine active line.
   - **Unsynced lyrics:** Display as a static scrollable text block. Allow manual scrolling.
   - **Enhanced (v2):** For karaoke mode, use `cueLine[].cue[]` for word-level highlighting. Use `byteStart`/`byteEnd` for precise substring highlighting within lines.

4. **UI considerations:**
   - Show "No lyrics available" state gracefully
   - Allow toggle between synced/unsynced display
   - Consider showing translation/pronunciation tracks alongside main (v2)
   - Smooth scroll animation between lines (CSS `scroll-behavior: smooth` or equivalent)
   - Current line should be centered vertically when possible

5. **Performance:**
   - Lyrics are typically small (< 10KB), fetch can happen on track load
   - Cache lyrics per track to avoid re-fetching on replay
   - No need to pre-fetch all lyrics for the queue

**Source:** [OpenSubsonic getLyricsBySongId](https://opensubsonic.netlify.app/docs/endpoints/getlyricsbysongid/)

---

## ReplayGain

### 1. Does Subsonic/OpenSubsonic Expose ReplayGain Data?

**Yes.** The OpenSubsonic API includes ReplayGain data in the `Child` response (track metadata).

**Source:** [OpenSubsonic Child response](https://opensubsonic.netlify.app/docs/responses/child/), [OpenSubsonic ReplayGain](https://opensubsonic.netlify.app/docs/responses/replaygain/)

### 2. Fields Available in the `Child` Response

**The `replayGain` object on `Child`:**

```json
{
  "replayGain": {
    "trackGain": 0.1,
    "albumGain": 1.1,
    "trackPeak": 9.2,
    "albumPeak": 9,
    "baseGain": 0,
    "fallbackGain": -8.1
  }
}
```

| Field          | Type   | Required | Description                                                                   |
| -------------- | ------ | -------- | ----------------------------------------------------------------------------- |
| `trackGain`    | number | No       | Track replay gain value in dB.                                                |
| `albumGain`    | number | No       | Album replay gain value in dB.                                                |
| `trackPeak`    | number | No       | Track peak amplitude (must be positive).                                      |
| `albumPeak`    | number | No       | Album peak amplitude (must be positive).                                      |
| `baseGain`     | number | No       | Base gain value in dB (e.g., Ogg Opus Output Gain).                           |
| `fallbackGain` | number | No       | Optional fallback gain to apply when the corresponding gain value is missing. |

**Important notes:**

- The `replayGain` field on `Child` must always be present (but may have all fields omitted)
- If specific gain data is not available from the source file, that field must be omitted
- Navidrome populates these from embedded tags: `REPLAYGAIN_TRACK_GAIN`, `REPLAYGAIN_ALBUM_GAIN`, `REPLAYGAIN_TRACK_PEAK`, `REPLAYGAIN_ALBUM_PEAK`

**Source:** [OpenSubsonic ReplayGain](https://opensubsonic.netlify.app/docs/responses/replaygain/), [Navidrome Implementation](https://github.com/navidrome/navidrome/commit/4641dc0b2bbdb0a381b40c1f90519a4f3490b016)

### 3. Applying ReplayGain in a Desktop Audio Player

**Algorithm (from the [Original ReplayGain Specification](https://wiki.hydrogenaudio.org/index.php?title=Original_ReplayGain_specification)):**

1. **Calculate gain factor from dB:**

   ```
   gain_factor = 10^(gain_dB / 20)
   ```

   Example: `trackGain = -3.5 dB` → `gain_factor = 10^(-3.5/20) ≈ 0.668`

2. **Apply gain to each audio sample:**

   ```
   output_sample = input_sample * gain_factor
   ```

3. **Clipping prevention:**
   If `trackPeak` (or `albumPeak`) is available:
   ```
   if (gain_factor * peak_amplitude > 1.0):
       gain_factor = 1.0 / peak_amplitude
   ```

**Source modes (player should expose as user setting):**

| Mode  | Use Case                | Behavior                                                                    |
| ----- | ----------------------- | --------------------------------------------------------------------------- |
| Track | Maximum normalization   | Apply `trackGain` to each track independently                               |
| Album | Preserve album dynamics | Apply `albumGain` to maintain relative levels within an album               |
| Auto  | Best of both            | Use `albumGain` when playing album in order, `trackGain` for shuffle/random |

**Fallback when gain data is missing:**

- Use `fallbackGain` if provided by server
- Otherwise, apply no gain adjustment (unity gain = 1.0)
- Consider a user-configurable "pre-amp" setting to adjust the baseline

**Implementation reference (DeaDBeeF Player):**

```c
// Convert dB to linear gain
float gain_factor = pow(10.0f, trackGain_dB / 20.0f);

// Apply pre-amp
gain_factor *= preamp_factor;

// Clipping prevention
if (gain_factor * trackPeak > 1.0f) {
    gain_factor = 1.0f / trackPeak;
}

// Apply to each sample
for (int i = 0; i < num_samples; i++) {
    samples[i] *= gain_factor;
}
```

**Practical considerations for Resonance:**

1. **When to apply:** Apply ReplayGain adjustment in the audio processing pipeline, BEFORE any other DSP effects.

2. **Per-track processing:** Recalculate gain factor when track changes (different `trackGain` values).

3. **User settings to expose:**
   - Enable/disable ReplayGain
   - Source mode: Track / Album / Auto / Off
   - Pre-amp (dB adjustment, default 0)
   - Clipping prevention: on/off

4. **Streaming context:** Since Resonance streams audio (not local files), the server provides the ReplayGain values in the `Child` response. The client applies gain to the decoded audio stream.

5. **Ogg Opus consideration:** The `baseGain` field accounts for Opus Output Gain, which is applied at the codec level. If present, it should be added to the ReplayGain adjustment:
   ```
   total_gain = replayGain + baseGain
   ```

**Source:** [Original ReplayGain Specification](https://wiki.hydrogenaudio.org/index.php?title=Original_ReplayGain_specification), [DeaDBeeF ReplayGain Implementation](https://github.com/DeaDBeeF-Player/deadbeef/blob/e9657f146680e73b987c983a524f87bec236972b/replaygain.c), [GStreamer rgvolume](https://gstreamer.freedesktop.org/documentation/replaygain/rgvolume.html)

---

## Implementation Recommendations

### Scrobbling Strategy for Resonance

```
Recommended approach:
1. On track start: Send scrobble(id, submission=false) as "Now Playing"
2. Track playback position internally
3. When position >= min(duration * 0.5, 240s):
   - Mark track as "eligible for scrobble"
4. On track end OR when eligible + user skips:
   - Send scrobble(id, submission=true, time=track_start_timestamp)
5. On network failure: Queue locally, retry with exponential backoff
```

### Lyrics Strategy for Resonance

```
1. On track load: Fetch getLyricsBySongId(id)
2. Store lyrics in memory (cache per track)
3. Display synced lyrics if available, else unsynced
4. Sync current line to playback position using line[].start + offset
5. Future: Support enhanced mode (v2) for karaoke if server supports it
```

### ReplayGain Strategy for Resonance

```
1. On track load: Read replayGain from Child response
2. Store gain values: trackGain, albumGain, trackPeak, albumPeak, baseGain
3. When starting playback:
   - Calculate gain_factor based on user's source mode setting
   - Apply clipping prevention if peak data available
   - Apply pre-amp adjustment
4. In audio pipeline: Multiply each sample by gain_factor
5. Expose user settings: enable, source mode, pre-amp, clipping prevention
```

---

## Summary of Key Sources

| Topic                            | Source                  | URL                                                                                                    |
| -------------------------------- | ----------------------- | ------------------------------------------------------------------------------------------------------ |
| Subsonic `scrobble` endpoint     | Subsonic API Docs       | https://www.subsonic.org/pages/api.jsp#scrobble                                                        |
| Scrobble endpoint (OpenSubsonic) | OpenSubsonic Spec       | https://opensubsonic.netlify.app/docs/endpoints/scrobble/                                              |
| When is a scrobble a scrobble    | Last.fm API             | https://www.last.fm/api/scrobbling                                                                     |
| ListenBrainz scrobble rules      | ListenBrainz API        | https://listenbrainz.readthedocs.io/en/production/dev/api/                                             |
| Navidrome scrobbling             | Navidrome Docs          | https://www.navidrome.org/docs/usage/features/scrobbling/                                              |
| Navidrome scrobble architecture  | Navidrome Source        | https://github.com/navidrome/navidrome/blob/220019a9/core/scrobbler/play_tracker.go                    |
| playbackReport extension         | OpenSubsonic Discussion | https://github.com/opensubsonic/open-subsonic-api/discussions/211                                      |
| Navidrome playbackReport PR      | GitHub PR #5442         | https://github.com/navidrome/navidrome/pull/5442                                                       |
| getLyricsBySongId endpoint       | OpenSubsonic Spec       | https://opensubsonic.netlify.app/docs/endpoints/getlyricsbysongid/                                     |
| structuredLyrics response        | OpenSubsonic Spec       | https://opensubsonic.netlify.app/docs/responses/structuredlyrics/                                      |
| songLyrics extension             | OpenSubsonic Spec       | https://opensubsonic.netlify.app/docs/extensions/songlyrics/                                           |
| LRC file format                  | Wikipedia               | https://en.wikipedia.org/wiki/LRC_(file_format)                                                        |
| ReplayGain on Child response     | OpenSubsonic Spec       | https://opensubsonic.netlify.app/docs/responses/replaygain/                                            |
| ReplayGain implementation        | Navidrome Commit        | https://github.com/navidrome/navidrome/commit/4641dc0b2bbdb0a381b40c1f90519a4f3490b016                 |
| Original ReplayGain Spec         | Hydrogenaudio Wiki      | https://wiki.hydrogenaudio.org/index.php?title=Original_ReplayGain_specification                       |
| DeaDBeeF RG implementation       | GitHub Source           | https://github.com/DeaDBeeF-Player/deadbeef/blob/e9657f146680e73b987c983a524f87bec236972b/replaygain.c |
| GStreamer rgvolume               | GStreamer Docs          | https://gstreamer.freedesktop.org/documentation/replaygain/rgvolume.html                               |

---

_This document was compiled from primary API documentation and open-source implementations. All URLs verified as of 2026-09-06._
