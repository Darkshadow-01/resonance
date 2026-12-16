    # 33 — Post-connect orientation + human copy

    Type: task
    Status: resolved
    Priority: P1
    Owner: product-manager, engineering-frontend-developer
    Blocked by: 06

    ## Problem

    No post-connect orientation; technical jargon in UI ('MD5 token transmitted in plaintext', 'Unlock your keyring (Secret Service / KWallet)', 'OpenSubsonic replayGain extension missing', 'Sync your Navidrome library to start listening'); Favorites/star/starred collision; no logo; missing meta description/theme-color/OG.

    ## Files to change

    `src/routes/+page.svelte`, `src/routes/login/+page.svelte`, `src/routes/settings/+page.svelte`, `src/app.html`, landing, brand assets

    ## Implementation approach

    Post-connect moment: 'Your library is ready.' / 'Try search.' / 'Start an album.' / 'Enable offline downloads.' Replace jargon with warm short copy (keep accuracy — e.g. 'Your password never leaves this device unhashed' style honesty without protocol names). Standardize on ONE term (choose 'Favorites'). Simple SVG mark or drop logo claim. Add meta description, theme-color, OG tags.

    ## Acceptance criteria

    - orientation appears once post-connect
- jargon strings gone (grep)
- single terminology
- meta tags present

    ## Tests required

    Copy tests: forbidden strings absent, orientation rendered once. app.html meta assertions.

    ## CI gate

    vitest + lint

    ## Evidence required

    test names; grep output

    ## Answer

    **Shipped.** Gates: `vitest run` **88 files / 1154 tests PASS** (baseline 87 / 1140) ·
    `eslint` **0 errors** (7 pre-existing warnings) · `svelte-check` **0 errors, 0 warnings**.

    ### Once-only post-connect orientation
    - `src/lib/services/prefs.ts`: `getOrientationSeen()` / `markOrientationSeen()`
      (`resonance.orientation_seen`; only `'true'` counts, SSR-safe).
    - `src/routes/+page.svelte`: dismissible card on the discover tab, gated on
      `auth.isAuthenticated && albums.length > 0` (so "ready" is true). The flag is written the
      moment the card is shown — a reload, tab hop or re-auth never repeats it; dismissing only
      hides it for the session. Copy: "Your library is ready." / "Try search." /
      "Start an album." / "Enable offline downloads."
    - Tests (`src/routes/__tests__/home-page.test.ts`):
      `shows once, records the flag when shown, and never repeats`,
      `offers the three first moves as real links`.

    ### Jargon → plain language (grep over `src/`, tests excluded: 0 matches)
    - Login HTTP warnings: "(MD5 token) will be transmitted in plaintext" →
      "Your password never leaves this device unhashed, but the sign-in key sent in its place
      travels in plain text on this network."; public-host warning says "sign-in key", not "token".
    - Keychain banners (login page + `auth.ts` `MSG_*`): "Unlock your keyring (Secret Service /
      KWallet)" → "unlock your keychain"; `InsecureHttpWarning` "login token" → "sign-in key".
    - Settings ReplayGain: "(OpenSubsonic replayGain extension missing)" →
      "Not available: your server does not store the volume tags this uses."
    - Empty states: "Sync your Navidrome library to …" → "Sync once and your music/albums/artists
      land here."
    - Tests: `src/lib/utils/__tests__/user-facing-copy.test.ts` →
      `never names the hash, the keychain backends, or the capability extension`;
      `InsecureHttpWarning.test.ts` assertion moved to /sign-in key/.

    ### One term: Favorites
    - Home: tab `Favorites`, shelves `Favorite Albums` / `Favorite Artists` / `Favorite Tracks`,
      empty state `No favorites yet` ("…to add it to Favorites"), sort labels `Sort favorite …`,
      `sort.ts` `Date added to Favorites`, Landing `Favorites sync both ways`.
    - `StarButton` already says "favorites" (heart icon) — aria labels left untouched.
    - Test: `keeps one term for the heart-shaped action: Favorites, never "starred"`.

    ### Mark + document metadata
    - New `src/lib/components/Common/BrandMark.svelte` (amber tile `#e8a43a` + play glyph,
      `aria-hidden`) in the landing nav and the login header; `static/mark.svg` serves the same
      geometry as the favicon; `docs/brand-guidelines.md` §3 no longer claims no logo exists.
    - `src/app.html`: `meta description`, `theme-color` `#141210` (== `--bg`), `og:type`,
      `og:site_name`, `og:title`, `og:description`.
    - Tests: `has a description, the theme colour, and Open Graph tags`,
      `serves the brand mark as the favicon`, `BrandMark and the favicon draw the same glyph`.
