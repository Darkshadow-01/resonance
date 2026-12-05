//! The design file and the code must agree.
//!
//! `design/resonance-design-system.figcraft` is the build spec the native
//! shells will be written from (the SvelteKit frontend is being replaced),
//! and `src/design-tokens.css` is what the app actually ships. Two files
//! holding the same design is the same failure this repository has already
//! had twice: the landing page advertised Opus, which the engine cannot
//! decode, and the copy claimed a bitrate behaviour the app did not have.
//!
//! So the design file is not prose and it is not trusted:
//!
//!   * `design/sync-tokens.py` rewrites its type and colour from
//!     `design/token-map.json`, and writes `design/resonance-spec.json` —
//!     the machine-readable half, which is what a native implementer reads.
//!   * This test holds that spec against the stylesheet: every colour
//!     variable must equal the token it names, every family used must be one
//!     of the three the product ships, and pure black must not appear.
//!
//! The check is deliberately cheap and total rather than clever: it reads
//! two files and compares them. It cannot pass vacuously, because the spec
//! is generated from the design file rather than written by hand.

#![allow(clippy::panic, clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read_json(relative: &str) -> Value {
    let path = repo_root().join(relative);
    let raw = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

/// Every `--name: value` the stylesheet declares. Colours are uppercased;
/// `rgba(...)` and `var(...)` values are skipped, because they are not
/// single values a design file can carry.
fn stylesheet_tokens() -> BTreeMap<String, String> {
    let path = repo_root().join("src/design-tokens.css");
    let raw = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut out = BTreeMap::new();
    for line in raw.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("--") else {
            continue;
        };
        let Some((name, value)) = rest.split_once(':') else {
            continue;
        };
        let value = value.split(';').next().unwrap_or("").trim();
        if value.is_empty() || value.starts_with("rgb") || value.starts_with("hsl") {
            continue;
        }
        let value = if value.starts_with('#') && value.len() == 7 {
            value.to_ascii_uppercase()
        } else {
            value.to_string()
        };
        out.insert(format!("--{}", name.trim()), value);
    }
    out
}

fn hex_channels(hex: &str) -> (i64, i64, i64) {
    let hex = hex.trim_start_matches('#');
    let parse = |i: usize| -> i64 { i64::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0) };
    (parse(0), parse(2), parse(4))
}

#[test]
fn every_colour_variable_equals_the_token_it_names() {
    let spec = read_json("design/resonance-spec.json");
    let tokens = stylesheet_tokens();
    let variables = spec["variables"].as_object().expect("spec has variables");

    assert!(
        variables.len() >= 12,
        "the spec carries {} variables; the design system has more",
        variables.len()
    );

    for (name, entry) in variables {
        let hex = entry["hex"].as_str().unwrap_or_default().to_string();
        let Some(token) = entry["token"].as_str() else {
            // The border variable is the one that names no plain token: the
            // stylesheet's border is rgba white over whatever is behind it.
            assert_eq!(
                name, "color/border",
                "{name} names no token; only color/border may be a composite"
            );
            continue;
        };
        let expected = tokens.get(token).unwrap_or_else(|| {
            panic!("{name} names {token}, which the stylesheet does not declare")
        });
        assert_eq!(
            hex.to_ascii_uppercase(),
            expected.to_ascii_uppercase(),
            "{name} is {hex} in the design file and {expected} in the stylesheet"
        );
    }
}

#[test]
fn the_border_variable_is_the_hairline_composited_over_the_canvas() {
    // --border is rgba(255, 255, 255, 0.08), which has no single value: it
    // depends on what is behind it. The design file carries the composite
    // over surface-1, and it has to be within a hair of it.
    let spec = read_json("design/resonance-spec.json");
    let tokens = stylesheet_tokens();
    let border = spec["variables"]["color/border"]["hex"]
        .as_str()
        .expect("color/border is in the spec");

    let surface1 = tokens["--color-surface-1"].clone();
    let (sr, sg, sb) = hex_channels(&surface1);
    let alpha = 0.08_f64;
    let expected = (
        (alpha * 255.0 + (1.0 - alpha) * sr as f64).round() as i64,
        (alpha * 255.0 + (1.0 - alpha) * sg as f64).round() as i64,
        (alpha * 255.0 + (1.0 - alpha) * sb as f64).round() as i64,
    );
    let actual = hex_channels(border);

    assert!(
        (actual.0 - expected.0).abs() <= 1
            && (actual.1 - expected.1).abs() <= 1
            && (actual.2 - expected.2).abs() <= 1,
        "color/border is {border}; 8% white over {surface1} is #{:02X}{:02X}{:02X}",
        expected.0,
        expected.1,
        expected.2
    );
}

#[test]
fn only_the_families_each_surface_is_allowed_uses() {
    let spec = read_json("design/resonance-spec.json");

    // The app's three faces. DESIGN.md §3 names them and §7 bans Inter.
    let app_families = ["DM Sans", "Instrument Serif", "JetBrains Mono"];
    // The marketing site adds one face of its own — the dot-matrix display
    // type — and the site's licence (CC BY 4.0) requires it to be credited.
    // It is a site face, so it is allowed on the site's page and nowhere else.
    let site_families = ["BubbledotICG-FinePos"];

    let screens = spec["screens"].as_array().expect("spec has screens");
    let mut seen_site_face = false;

    for screen in screens {
        let page = screen["page"].as_str().unwrap_or("?");
        let is_site = page.contains("Website");
        let fonts = screen["fonts"].as_object().expect("screen has fonts");
        for (family, count) in fonts {
            let allowed = if is_site {
                app_families.contains(&family.as_str()) || site_families.contains(&family.as_str())
            } else {
                app_families.contains(&family.as_str())
            };
            assert!(
                allowed,
                "{page} uses {family} ({count} layers); it may only use {app_families:?}{}",
                if is_site {
                    " plus the site's own display face"
                } else {
                    ""
                }
            );
        }
        if is_site {
            seen_site_face = true;
        }
    }

    assert!(
        seen_site_face,
        "the spec has no Website screen; the site's own display face has nowhere to live"
    );

    // And the display face is a 400-only serif, so every weight request on
    // the app's display face must have collapsed to Regular — a SemiBold
    // request would be a synthetic weight, which §3 bans.
    let styles = spec["textStyles"].as_object().expect("spec has textStyles");
    for name in ["Design/Display 56", "Design/Heading 32"] {
        let style = styles
            .get(name)
            .unwrap_or_else(|| panic!("the spec has no {name} text style"));
        assert_eq!(
            style["family"], "Instrument Serif",
            "{name} is not the display face"
        );
        assert_eq!(
            style["weight"], "Regular",
            "{name} asks for a weight Instrument Serif does not have"
        );
    }
}

#[test]
fn the_artboards_carry_no_pure_black() {
    let spec = read_json("design/resonance-spec.json");
    let colours = spec["coloursUsed"]
        .as_object()
        .expect("spec has coloursUsed");

    for (hex, count) in colours {
        assert_ne!(
            hex.to_ascii_uppercase(),
            "#000000",
            "the design file uses pure black on {count} layer(s); DESIGN.md §7 bans it"
        );
    }
}

#[test]
fn every_colour_the_map_produces_is_a_token_the_product_declares() {
    // The map is the file that decides what an off-token colour becomes. If
    // it names a value the stylesheet does not declare, the sweep would move
    // the design file away from the code rather than toward it.
    let map = read_json("design/token-map.json");
    let tokens = stylesheet_tokens();
    let declared: Vec<String> = tokens
        .values()
        .filter(|v| v.starts_with('#'))
        .cloned()
        .collect();

    let colours = map["colors"].as_object().expect("the map has colours");
    assert!(
        colours.len() >= 40,
        "the map carries {} entries",
        colours.len()
    );

    for (from, entry) in colours {
        let to = entry["to"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_uppercase();
        assert!(
            declared.contains(&to),
            "the map sends {from} to {to}, which the stylesheet does not declare"
        );
        assert!(
            entry["token"].as_str().is_some(),
            "the map sends {from} to {to} without naming the token it lands on"
        );
    }
}

#[test]
fn the_spec_carries_the_screens_the_native_shells_are_built_from() {
    let spec = read_json("design/resonance-spec.json");
    let screens = spec["screens"].as_array().expect("spec has screens");

    let names: Vec<&str> = screens.iter().filter_map(|s| s["page"].as_str()).collect();

    for expected in [
        "01 · Foundations",
        "02 · Components",
        "03 · Desktop",
        "04 · Mobile",
        "05 · Tablet",
        "07 · Landing",
    ] {
        assert!(
            names.contains(&expected),
            "the spec has no {expected} screen; found {names:?}"
        );
    }

    // Every screen must carry at least one frame, or the page is empty and a
    // native implementer would find nothing to build.
    for screen in screens {
        let frames = screen["frames"].as_array().expect("frames is an array");
        assert!(
            !frames.is_empty(),
            "{} carries no frames",
            screen["page"].as_str().unwrap_or("?")
        );
    }
}
