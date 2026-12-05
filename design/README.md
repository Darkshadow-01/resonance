# The design system

`resonance-design-system.figcraft` is the build spec for Resonance's screens.
It is the file the native shells (the desktop and Android UIs that replace
the SvelteKit frontend) will be written from, so it has to say the same
things the app says.

```
design/
  resonance-design-system.figcraft   the file
  token-map.json                      every historical value → the token it lands on
  sync-tokens.py                      applies the map, writes the spec
  resonance-spec.json                 the machine-readable half (generated)
```

## How the file and the code are kept together

The code owns the tokens: `src/design-tokens.css`. The design file used to
own its own — a generic light/dark set with Inter and Source Serif 4, a
cream light mode the product does not have, and a pure black that
`DESIGN.md` §7 bans. That is the same failure this repository has already had
twice in the landing copy: the page advertised Opus, which the engine cannot
decode, and it claimed a bitrate behaviour the app did not have.

So the connection is executable, not promised:

| What                          | How it is held                                                           |
| ----------------------------- | ------------------------------------------------------------------------ |
| The colour variables          | `src-tauri/tests/design_file.rs` compares each one to the token it names |
| The type styles               | the same test checks the families and weights against `DESIGN.md` §3     |
| Every layer's font and colour | `design/sync-tokens.py` rewrites them from `design/token-map.json`       |
| The map itself                | the test holds every target to a token the stylesheet declares           |

```bash
python3 design/sync-tokens.py            # rewrite the file, regenerate the spec
python3 design/sync-tokens.py --check    # report drift, change nothing
```

The script is idempotent — a second run reports no change. Run it after
editing the artboards, and run `--check` in CI so a drift cannot land.

## The fonts have to be installed for the file to render true

The file names the product's four faces: **DM Sans**, **Instrument Serif**
and **JetBrains Mono** (the app's), plus **BubbledotICG-FinePos** (the
marketing site's display face, CC BY 4.0). The first three are the app's own
files; the fourth is one download from OnlineWebFonts.

A viewer that does not have them substitutes, and the file will look wrong
rather than fail — so install them before opening it:

```bash
# the app's three, converted from the woff2 the repo already ships
python3 - <<'PY'
from fontTools.ttLib import TTFont
import pathlib
out = pathlib.Path.home() / ".local/share/fonts"
out.mkdir(parents=True, exist_ok=True)
for src, dst in {
    "dm-sans-latin-300-700-normal.woff2": "DMSans-Variable.ttf",
    "jetbrains-mono-latin-400-500-normal.woff2": "JetBrainsMono-Variable.ttf",
    "instrument-serif-latin-400-normal.woff2": "InstrumentSerif-Regular.ttf",
}.items():
    font = TTFont(str(pathlib.Path("static/fonts") / src))
    font.flavor = None
    font.save(str(out / dst))
PY
fc-cache -f

# the site's display face
curl -sS "https://db.onlinewebfonts.com/t/8cb707a9b8a73f8a7403336b861c3074.ttf" \
  -o ~/.local/share/fonts/BubbledotICG-FinePos.ttf
fc-cache -f
```

The DM Sans subset Google serves is named "DM Sans 9pt" (an optical-size
named instance); renaming its family to `DM Sans` is what makes it match the
token the stylesheet declares.

## The pages

| Page             | What it is                                                                                           |
| ---------------- | ---------------------------------------------------------------------------------------------------- |
| 01 · Foundations | the token set                                                                                        |
| 02 · Components  | the kit the screens are built from — `Legacy · Components (v1)` is kept for the record               |
| 03 · Desktop     | the desktop app                                                                                      |
| 04 · Mobile      | the phone app                                                                                        |
| 05 · Tablet      | the tablet app                                                                                       |
| 06 · Prototype   | the flows                                                                                            |
| 07 · Landing     | the app's signed-out landing page — the design of `Landing.svelte`, which the native rewrite removes |
| 08 · Website     | the public site in `website/`, at 1440×900 and 390×844                                               |

## What is not settled

The prototype links live on the interactive layers, not on the frames, and
they are not wired: `06 · Prototype` names three flows and connects none of
them. That is the next piece of work in this folder, and it wants someone
who can click through the screens.
