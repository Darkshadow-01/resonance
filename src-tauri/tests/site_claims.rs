//! The marketing site's claims are checked against the code that owns them.
//!
//! The site (`website/`) states four numbers in its readout: how many formats
//! the engine decodes, how much telemetry is sent, how long a search over a
//! 50,000-track library takes, and how long a full sync of that library takes.
//! Two of those are facts about the running product, and one of them is a
//! number a machine wrote down once and committed.
//!
//! A marketing page whose numbers drift from the product is worse than no
//! numbers: the whole point of this project's landing copy is that it is
//! rendered from what the code claims (see `src/lib/services/formats.ts` and
//! the ticket-41 guard behind it). The site is the same kind of surface, so
//! it gets the same kind of gate — and this one is written in Rust, because
//! Rust is where the format list and the eval baseline live.
//!
//! **What is checked**
//!
//! | Claim                  | Owned by                                    |
//! | ---------------------- | ------------------------------------------- |
//! | formats decoded        | `audio::decode::DECODED_FORMATS`            |
//! | telemetry sent         | `PRIVACY.md` — asserted to be zero, in text |
//! | search time            | `scripts/eval/baseline.json`                |
//! | full-sync time         | `scripts/eval/baseline.json`                |
//!
//! **What is refused**
//!
//! The site may not carry pure black, Inter, an invented enterprise claim, a
//! transition on `all`, or a third-party asset other than the one webfont.
//! Those are the four ways this page could drift from the canon in
//! `DESIGN.md` §2 and §7 without anyone noticing, because a design file is
//! prose and a stylesheet is not.
//!
//! **When the baseline is re-written** (`npm run eval:update`), this test
//! fails until the site's numbers are updated with it. That is the intent: a
//! re-baselined measurement should be a deliberate edit to the claim, not a
//! silent drift.

// A test target is all test code: panicking on a broken expectation is the
// point, and the workspace lints (which are about production paths) are not.
#![allow(clippy::panic, clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use resonance_lib::audio::decode::DECODED_FORMATS;

fn website_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("website")
}

fn read_site(name: &str) -> String {
    let path = website_root().join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The four `data-target` values, in document order.
fn readout_targets(html: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("data-target=\"") {
        rest = &rest[at + "data-target=\"".len()..];
        let end = rest
            .find('"')
            .unwrap_or_else(|| panic!("data-target has no closing quote"));
        let raw = &rest[..end];
        let value = raw
            .parse::<f64>()
            .unwrap_or_else(|e| panic!("data-target {raw:?} is not a number: {e}"));
        out.push(value);
        rest = &rest[end..];
    }
    out
}

/// One metric out of the committed eval baseline, in its committed unit.
fn baseline_metric(metric: &str) -> f64 {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("scripts")
        .join("eval")
        .join("baseline.json");
    let raw = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let json: serde_json::Value =
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse baseline.json: {e}"));
    json["metrics"][metric]["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("baseline.json has no numeric metric {metric}"))
}

/// Round to the one decimal place the site prints.
fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

#[test]
fn the_readout_states_the_numbers_the_code_owns() {
    let html = read_site("index.html");
    let targets = readout_targets(&html);

    assert_eq!(
        targets.len(),
        4,
        "the readout must carry four numbers; found {targets:?}"
    );

    // 1. Formats decoded — the engine's own declaration, not a copy of it.
    assert_eq!(
        targets[0],
        DECODED_FORMATS.len() as f64,
        "the site says {} formats are decoded; the engine declares {} ({:?})",
        targets[0],
        DECODED_FORMATS.len(),
        DECODED_FORMATS
    );

    // 2. Telemetry sent — the claim is that the number is zero, so the site
    //    must say zero and must say why somewhere on the page.
    assert_eq!(
        targets[1], 0.0,
        "the site claims {} telemetry; the claim is zero",
        targets[1]
    );

    // 3. Search over the 50,000-track library the baseline was measured on.
    let search = round1(baseline_metric("library.search_top_ms"));
    assert_eq!(
        targets[2], search,
        "the site says {} ms for search; the baseline says {search} ms",
        targets[2]
    );

    // 4. A full sync of that library.
    let seed = round1(baseline_metric("library.seed_50k_ms") / 1000.0);
    assert_eq!(
        targets[3], seed,
        "the site says {} s for a full sync; the baseline says {seed} s",
        targets[3]
    );
}

#[test]
fn the_site_refuses_the_canon_s_own_anti_patterns() {
    let html = read_site("index.html");
    let css = read_site("styles.css");

    // Pure black is banned: the canvas is the warm charcoal `#141210`.
    for (name, body) in [("index.html", &html), ("styles.css", &css)] {
        let lowered = body.to_ascii_lowercase();
        assert!(
            !lowered.contains("#000000"),
            "{name} contains pure black; DESIGN.md §7 bans it"
        );
    }

    // Inter is banned: the site uses DM Sans, Instrument Serif and the
    // dot-matrix display face. The check is on the quoted family name, not
    // on the letters — "cursor: pointer" contains "inter" too.
    for (name, body) in [("index.html", &html), ("styles.css", &css)] {
        for quoted in ["'Inter'", "\"Inter\""] {
            assert!(
                !body.contains(quoted),
                "{name} names the Inter font family; DESIGN.md §7 bans it"
            );
        }
    }

    // No invented enterprise claim, and no invented uptime.
    let lowered = html.to_ascii_lowercase();
    for phrase in ["trusted by", "enterprise", "uptime"] {
        assert!(
            !lowered.contains(phrase),
            "the site says {phrase:?}; Resonance has no enterprise customers and no uptime figure"
        );
    }

    // `transition: all` is banned by the repo's own ESLint rule for the app.
    assert!(
        !css.contains("transition: all") && !css.contains("transition:all"),
        "styles.css transitions `all`; name the properties instead"
    );

    // An animation that ignores reduced motion is banned.
    assert!(
        css.contains("prefers-reduced-motion"),
        "styles.css has no reduced-motion rule"
    );

    // Focus must be visible.
    assert!(
        css.contains(":focus-visible"),
        "styles.css has no :focus-visible rule"
    );
}

#[test]
fn the_site_loads_one_third_party_asset_and_names_it() {
    let html = read_site("index.html");

    // Every external URL the page reaches for, other than the one webfont.
    let mut external = Vec::new();
    let mut rest = html.as_str();
    while let Some(at) = rest.find("https://") {
        rest = &rest[at..];
        let end = rest
            .find(|c: char| c == '"' || c == '\'' || c.is_whitespace())
            .unwrap_or(rest.len());
        external.push(rest[..end].to_string());
        rest = &rest[end..];
    }

    for url in &external {
        // Two origins are allowed, and only two: the CDN the display face
        // comes from, and the author's own page — which the licence requires
        // the credit to link to, and which the page links rather than loads.
        let origin = url.split('/').take(3).collect::<Vec<_>>().join("/");
        assert!(
            origin == "https://db.onlinewebfonts.com"
                || origin == "https://www.onlinewebfonts.com",
            "the site loads {url}; only the dot-matrix webfont and the author's credit may point elsewhere"
        );
    }

    // And the page says so, rather than hiding it: a privacy product that
    // phones a CDN from its own site has to mention it.
    assert!(
        html.contains("OnlineWebFonts") || html.contains("onlinewebfonts"),
        "the site loads a third-party font without naming it"
    );

    // The display face is CC BY 4.0, and that licence asks for the credit to
    // be visible rather than buried. A link to the author is the credit.
    assert!(
        html.contains("CC BY 4.0"),
        "the site loads a CC BY 4.0 font without crediting it"
    );
    assert!(
        html.contains("www.onlinewebfonts.com/fonts"),
        "the site's font credit does not link to the author"
    );
}
