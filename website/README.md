# Resonance — marketing site

The public site. Static HTML, CSS and vanilla JavaScript: no framework, no
build step, no dependency that has to be installed to view it.

```
website/
  index.html      the four views
  styles.css      every colour and every family, as a token
  main.js         the ambient plate, view switching, the menu, the counters
  fonts/          the app's own three families, copied from static/fonts/
  assets/         the groove mark
  scripts/        verify.mjs — drives the site in a real browser
```

## Run it

```bash
# any static server; there is nothing to build
python3 -m http.server 8080 --directory website
```

## Check it

```bash
node website/scripts/verify.mjs
```

It serves the folder over http and drives it in Chromium: one viewport and no
scrollbar at six sizes, the four views switching, the readout landing on its
real numbers, axe finding nothing, and screenshots written to
`website/.screenshots/` (git-ignored).

## The claims are gated, not written

The readout states four numbers. None of them is typed by hand:

| Number          | Owned by                                                |
| --------------- | ------------------------------------------------------- |
| formats decoded | `DECODED_FORMATS` in `src-tauri/src/audio/decode.rs`    |
| telemetry sent  | `PRIVACY.md` — the claim is zero                        |
| search time     | `library.search_top_ms` in `scripts/eval/baseline.json` |
| full-sync time  | `library.seed_50k_ms` in the same baseline              |

`src-tauri/tests/site_claims.rs` reads the site and those three sources and
fails if they disagree. The same test refuses pure black, Inter, an invented
enterprise claim, `transition: all`, a missing reduced-motion rule, and any
third-party asset other than the one webfont.

**When the baseline is re-written** (`npm run eval:update`), the site must be
updated with it. That is the point: a re-baselined measurement should be a
deliberate edit to the claim, not a silent drift.

## What is deliberate here

- **One viewport.** The page never scrolls. The nav switches views inside the
  same frame, and each view carries its own composition over the same plate.
- **The plate is drawn, not filmed.** A record groove turning under a light
  that travels across it, on a canvas, at a deliberately low internal
  resolution so the per-frame fill is cheap. It freezes under
  `prefers-reduced-motion` and stops when the tab is hidden.
- **The type is the app's type, plus one face.** DM Sans, Instrument Serif and
  JetBrains Mono are the app's own files. `BubbledotICG-FinePos` is the only
  addition, used for the headline and the readout glyphs, and it is the one
  request the site makes to a third party — which the Privacy view says out
  loud.
- **One amber action per screen.** The call to action is amber with a `#141210`
  label (8.8:1). Everything else is neutral.
- **The Download view has no button.** There is no published release and no
  signing key, so a link that goes nowhere would be the one untruth on the
  page. It states the release's position instead.

## What it is not

Not the app. The app lives in `src/` and `src-tauri/`; this folder is the
public face of the project and shares its tokens, not its code.
