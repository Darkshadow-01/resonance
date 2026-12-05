#!/usr/bin/env python3
"""Sync the design file's type and colour to the tokens the code owns.

`design/resonance-design-system.figcraft` is a zip whose `document.json` is
the whole design. This script rewrites the parts of it that drifted from
`src/design-tokens.css` and `DESIGN.md`:

  * fonts  — Inter and Source Serif 4 become DM Sans and Instrument Serif;
  * colours — every off-token hex becomes the token it was approximating,
    including the one pure black, which DESIGN.md §7 bans.

The map lives in `design/token-map.json` and every entry names the token it
lands on, because a colour with no owner is how a design file drifts away
from the product. Nothing else in the file is touched.

The script is idempotent: run it twice and the second run reports no change.
`src-tauri/tests/design_file.rs` checks the result — the file, the map and the
stylesheet must agree.

    python3 design/sync-tokens.py            # rewrite the file in place
    python3 design/sync-tokens.py --check    # report drift, change nothing
"""

from __future__ import annotations

import argparse
import json
import pathlib
import shutil
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
DESIGN = ROOT / "design" / "resonance-design-system.figcraft"
MAP_FILE = ROOT / "design" / "token-map.json"
TOKENS = ROOT / "src" / "design-tokens.css"


def hex_of(colour: dict) -> str:
    return "#%02X%02X%02X" % (
        round(colour["r"] * 255),
        round(colour["g"] * 255),
        round(colour["b"] * 255),
    )


def rgb_of(value: str) -> dict:
    value = value.lstrip("#")
    return {
        "r": int(value[0:2], 16) / 255,
        "g": int(value[2:4], 16) / 255,
        "b": int(value[4:6], 16) / 255,
        "a": 1.0,
    }


def canonical_tokens() -> dict[str, str]:
    """Every token the stylesheet declares, read from the stylesheet itself.

    Colours come back as `#rrggbb`; the rest keep their declared value, so
    the radius and motion scales reach the spec too.
    """
    found: dict[str, str] = {}
    for line in TOKENS.read_text().splitlines():
        line = line.strip()
        if not line.startswith("--"):
            continue
        name, _, value = line.partition(":")
        value = value.split(";")[0].strip()
        if not value:
            continue
        if value.startswith("#") and len(value) == 7:
            value = value.upper()
        elif value.startswith("rgb") or value.startswith("hsl"):
            continue
        found[name.strip()] = value
    return found


def walk(node: dict, nodes: dict):
    yield node
    for child in node.get("children") or []:
        child_node = nodes.get(str(child))
        if child_node:
            yield from walk(child_node, nodes)


def apply_fonts(doc: dict, fonts: dict) -> int:
    changed = 0
    for node in doc["nodes"].values():
        if node.get("type") != "text":
            continue
        style = node.get("style") or {}
        family = style.get("font_family")
        rule = fonts.get(family)
        if not rule:
            continue
        styles = rule.get("styles", {})
        target_style = styles.get(style.get("font_style"))
        if target_style is None:
            continue
        if style.get("font_family") != rule["family"] or style.get("font_style") != target_style:
            style["font_family"] = rule["family"]
            style["font_style"] = target_style
            changed += 1
    return changed


def apply_colours(doc: dict, colours: dict) -> int:
    changed = 0
    for node in doc["nodes"].values():
        for slot in ("fills", "strokes"):
            for paint in node.get(slot) or []:
                if paint.get("type") == "solid":
                    if (paint.get("color") or {}).get("a", 1) != 1:
                        # A transparent fill is a hole, not a colour: remapping
                        # it would turn a stroke-only shape into a filled one.
                        continue
                    current = hex_of(paint["color"])
                    rule = colours.get(current)
                    if rule:
                        paint["color"] = rgb_of(rule["to"])
                        changed += 1
                elif paint.get("type") == "gradient":
                    for stop in paint.get("stops") or []:
                        if (stop.get("color") or {}).get("a", 1) != 1:
                            continue
                        current = hex_of(stop["color"])
                        rule = colours.get(current)
                        if rule:
                            stop["color"] = rgb_of(rule["to"])
                            changed += 1
    return changed


def rewrite_zip(path: pathlib.Path, document: dict) -> None:
    """Replace document.json inside the archive, keeping every other entry."""
    temp = path.with_suffix(".figcraft.tmp")
    with zipfile.ZipFile(path) as src, zipfile.ZipFile(
        temp, "w", zipfile.ZIP_DEFLATED
    ) as dst:
        for item in src.infolist():
            if item.filename == "document.json":
                dst.writestr(item, json.dumps(document, separators=(",", ":")))
            else:
                dst.writestr(item, src.read(item.filename))
    shutil.move(str(temp), str(path))


# ── The spec ─────────────────────────────────────────────────────────────
#
# `design/resonance-spec.json` is the machine-readable half of the design
# system: what the tokens are, what type styles exist, what screens the file
# carries, and — the part that matters — which colours and families the
# artboards actually use. It is generated, never hand-written, and
# `src-tauri/tests/design_file.rs` holds it against `src/design-tokens.css`.

SPEC = ROOT / "design" / "resonance-spec.json"

# Which design variable stands for which stylesheet token.
VARIABLE_TO_TOKEN = {
    "color/bg": "--color-surface-0",
    "color/fg": "--text-primary",
    "color/surface": "--color-surface-1",
    "color/surface2": "--color-surface-2",
    "color/surface3": "--color-surface-3",
    "color/surface4": "--color-surface-4",
    "color/textSecondary": "--text-secondary",
    "color/textTertiary": "--text-tertiary",
    "color/textMuted": "--text-muted",
    "color/primary": "--color-amber-400",
    "color/accent": "--color-coral-500",
    "color/success": "--color-teal-400",
}


def build_spec(document: dict, tokens: dict[str, str]) -> dict:
    fonts: dict[str, int] = {}
    colours: dict[str, int] = {}

    def count(node):
        if node.get("type") == "text":
            style = node.get("style") or {}
            family = style.get("font_family")
            if family:
                fonts[family] = fonts.get(family, 0) + 1
        for slot in ("fills", "strokes"):
            for paint in node.get(slot) or []:
                if paint.get("type") == "solid":
                    key = hex_of(paint["color"])
                elif paint.get("type") == "gradient":
                    for stop in paint.get("stops") or []:
                        key = hex_of(stop["color"])
                        colours[key] = colours.get(key, 0) + 1
                    continue
                else:
                    continue
                colours[key] = colours.get(key, 0) + 1

    for node in document["nodes"].values():
        count(node)

    variables = {}
    for collection in document.get("variables", {}).get("collections", []):
        for mode in collection.get("modes", []):
            if mode.get("name") != "Dark":
                continue
            for variable in document["variables"].get("variables", []):
                value = (variable.get("values") or {}).get(mode.get("id"))
                if not value:
                    continue
                colour = value.get("value") or {}
                variables[variable["name"]] = {
                    "hex": hex_of(colour),
                    "token": VARIABLE_TO_TOKEN.get(variable["name"]),
                    "description": variable.get("description", ""),
                }

    styles = {}
    for style in document.get("styles", []):
        if style.get("type") != "text":
            continue
        value = style.get("style") or {}
        styles[style["name"]] = {
            "family": value.get("font_family"),
            "weight": value.get("font_style"),
            "size": value.get("font_size"),
            "lineHeight": (value.get("line_height") or {}).get("value"),
            "tracking": (value.get("letter_spacing") or {}).get("value"),
        }

    screens = []
    for page_id in document.get("pages", []):
        page = document["nodes"].get(str(page_id))
        if not page:
            continue
        page_fonts: dict[str, int] = {}
        for child in page.get("children") or []:
            child_node = document["nodes"].get(str(child))
            if not child_node:
                continue
            for node in walk(child_node, document["nodes"]):
                if node.get("type") != "text":
                    continue
                family = (node.get("style") or {}).get("font_family")
                if family:
                    page_fonts[family] = page_fonts.get(family, 0) + 1
        screens.append(
            {
                "page": page.get("name"),
                "fonts": dict(sorted(page_fonts.items())),
                "frames": [
                    {
                        "name": document["nodes"][str(child)].get("name"),
                        "width": document["nodes"][str(child)].get("width"),
                        "height": document["nodes"][str(child)].get("height"),
                    }
                    for child in page.get("children") or []
                    if str(child) in document["nodes"]
                ],
            }
        )

    # The semantic text tiers. The size scale (--text-2xs … --text-6xl) is
    # deliberately not here: it is a type scale, and it lives in `typeScale`.
    text_tokens = (
        "--text-primary",
        "--text-secondary",
        "--text-tertiary",
        "--text-muted",
        "--text-disabled",
        "--text-inverse",
    )
    size_tokens = (
        "--text-2xs",
        "--text-xs",
        "--text-sm",
        "--text-base",
        "--text-lg",
        "--text-xl",
        "--text-2xl",
        "--text-3xl",
        "--text-4xl",
        "--text-5xl",
        "--text-6xl",
    )

    return {
        "$comment": [
            "Generated by design/sync-tokens.py — do not hand-edit.",
            "The colour and type values come from src/design-tokens.css and",
            "DESIGN.md; the fonts and colours actually used come from the",
            "FigCraft document; the variables are the file's own, checked",
            "against the stylesheet by src-tauri/tests/design_file.rs.",
        ],
        "tokens": {
            "color": {k: v for k, v in tokens.items() if k.startswith("--color-")},
            "text": {k: tokens[k] for k in text_tokens if k in tokens},
            "typeScale": {k: tokens[k] for k in size_tokens if k in tokens},
            "radius": {k: v for k, v in tokens.items() if k.startswith("--radius-")},
            "motion": {
                k: v
                for k, v in tokens.items()
                if k.startswith("--transition-duration-") or k == "--ease-out"
            },
            "borders": {k: v for k, v in tokens.items() if k.startswith("--border")},
        },
        "variables": variables,
        "textStyles": styles,
        "fontsUsed": dict(sorted(fonts.items())),
        "coloursUsed": dict(sorted(colours.items())),
        "screens": screens,
    }



def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="report the drift without writing anything",
    )
    args = parser.parse_args()

    mapping = json.loads(MAP_FILE.read_text())
    tokens = canonical_tokens()

    with zipfile.ZipFile(DESIGN) as archive:
        document = json.loads(archive.read("document.json"))

    fonts_changed = apply_fonts(document, mapping["fonts"])
    colours_changed = apply_colours(document, mapping["colors"])

    print(f"fonts rewritten   : {fonts_changed}")
    print(f"colours rewritten : {colours_changed}")
    print(f"canonical tokens read from {TOKENS.name}: {len(tokens)}")

    spec = build_spec(document, tokens)
    spec_changed = True
    if SPEC.exists():
        try:
            spec_changed = json.loads(SPEC.read_text()) != spec
        except json.JSONDecodeError:
            spec_changed = True

    if args.check:
        if fonts_changed or colours_changed or spec_changed:
            print("DRIFT: the design file does not match the map")
            return 1
        print("in sync")
        return 0

    rewrite_zip(DESIGN, document)
    SPEC.write_text(json.dumps(spec, indent=2) + "\n")
    print(f"rewrote {DESIGN.relative_to(ROOT)}")
    print(f"wrote   {SPEC.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
