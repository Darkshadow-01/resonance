import AxeBuilder from '@axe-core/playwright';
import type { Page } from '@playwright/test';
import { DESKTOP_VIEWPORT, VIEWPORT_LIST, expect, test } from './fixtures/test';

/**
 * Accessibility gate — axe-core over the real app, WCAG 2.0/2.1 A + AA.
 *
 * There was no automated accessibility check in this repo. The contrast maths
 * that *is* checked (`contrast.test.ts`, the glass probe) only covers colour on
 * tokens; nothing walked the rendered DOM, so a missing label, a nested
 * interactive, a heading-order break or a scrollable region with no keyboard
 * path could ship green. This file is that gate, and it runs inside the existing
 * `e2e` CI job — the harness (browser, dev server, Tauri shim) already exists
 * there, so a second job would only duplicate minutes, not coverage.
 *
 * Scope, stated honestly:
 *
 *   - **WCAG 2.0/2.1 levels A and AA**, which is the level DESIGN.md commits to.
 *     WCAG 2.2 AA is deliberately not in the tag list yet: its headline addition
 *     is *target size* (2.5.8), which the app is built around (`min-h-11`, the
 *     44px touch floor in the ticket-42 contract) but which axe measures against
 *     every icon button on every screen. That is a real, separable decision —
 *     turn it on, watch what it says, fix or justify — not something to smuggle
 *     in under a gate that has never run. The tag list is one line.
 *   - **Assertions are on `violations` only.** `incomplete` (axe's "needs
 *     review" bucket — most often colour contrast over a `backdrop-filter`
 *     surface, where it cannot compute the composite) is *reported*, not
 *     asserted: failing on a rule axe itself declines to decide would make the
 *     gate lie in the other direction. The counts are logged on every run.
 *   - **No exclusions and no `disableRules`.** Nothing here is allow-listed. A
 *     genuinely uncertain rule gets a comment and, at most, removal from the tag
 *     list — never a silent per-target waiver that hides a real defect on the
 *     next screen.
 */

/** The WCAG tags this gate enforces. One line, by design (see the note above). */
const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'] as const;

type AxeResults = Awaited<ReturnType<InstanceType<typeof AxeBuilder>['analyze']>>;

/** A compact, copy-pasteable report — the failure message *is* the finding. */
function formatViolations(violations: AxeResults['violations']): string {
  if (violations.length === 0) return 'no violations';
  return violations
    .map((v) => {
      const shown = v.nodes.slice(0, 4).map((n) => {
        // `failureSummary` carries the measurement for colour-contrast (the two
        // ratios and the colours) and the reason for the aria rules, so it is
        // the line that actually says what to change.
        const why = (n.failureSummary ?? '')
          .split('\n')
          .map((l) => l.trim())
          .filter(Boolean)
          .map((l) => `        ${l}`);
        return [
          `      ${n.target.join(' ')}`,
          `        html: ${n.html.slice(0, 160)}`,
          ...why,
        ].join('\n');
      });
      const more =
        v.nodes.length > shown.length ? [`      …and ${v.nodes.length - shown.length} more`] : [];
      return [`  [${v.impact ?? 'n/a'}] ${v.id}: ${v.help}`, ...shown, ...more].join('\n');
    })
    .join('\n');
}

/**
 * Scan the current document and assert it is clean, reporting everything either
 * way. `label` is the screen + viewport, so a red run names where to look.
 *
 * **Animations are stopped first.** Every entry animation in this app starts at
 * `opacity: 0` and uses `both` fill with a staggered delay, so an element that
 * has not started its animation yet is rendered fully transparent and one
 * mid-flight is partially transparent — axe then measures the *animation*
 * instead of the design. The first run of this gate proved it: the landing
 * illustration reported `--text-muted` at 3.06:1, which is not the token, it is
 * the token at ~70% opacity three stagger steps from finishing. Killing
 * animations (and transitions) makes the scan deterministic across machines and
 * measures the settled frame a reduced-motion user sees anyway.
 */
async function expectNoViolations(page: Page, label: string): Promise<void> {
  await page.addStyleTag({
    content: `*, *::before, *::after {
      animation: none !important;
      transition: none !important;
    }`,
  });

  const results = await new AxeBuilder({ page }).withTags([...WCAG_TAGS]).analyze();

  // Report every scan, not just the failures: a rule that silently stops
  // matching (a screen refactor, a selector change) should be visible in the
  // passing output too.
  console.log(
    `a11y ${label}: ${results.violations.length} violation(s), ` +
      `${results.incomplete.length} incomplete, ${results.passes.length} rule(s) passed`,
  );
  if (results.violations.length > 0) {
    console.log(`a11y ${label} — violations:\n${formatViolations(results.violations)}`);
  }

  // Assert on the *count*, and keep the detail in the message: asserting on the
  // array makes Playwright print a multi-thousand-line object diff that buries
  // the finding the gate exists to surface.
  expect(results.violations.length, `${label}\n${formatViolations(results.violations)}`).toBe(0);
}

/** A route to sweep, plus the thing whose visibility proves the screen settled. */
interface Screen {
  name: string;
  path: string;
  /** Resolve once the screen's own content is on screen (cold-compile safe). */
  settle: (page: Page) => Promise<void>;
}

/**
 * How long a screen's own content may take to appear.
 *
 * Between the global 20 s `expect` budget and the 30 s per-test budget: a cold
 * Vite compile is what this covers, and the point of the number is that the
 * **locator** reports the failure (which screen, which element) rather than the
 * test timing out with nothing said.
 */
const SETTLE_TIMEOUT = 25_000;

/** The two screens a signed-out visitor can reach. */
const PUBLIC_SCREENS: Screen[] = [
  {
    name: 'landing',
    path: '/',
    settle: async (page) => {
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'login',
    path: '/login',
    settle: async (page) => {
      await expect(page.getByLabel('Server URL')).toBeVisible({ timeout: SETTLE_TIMEOUT });
    },
  },
];

/** Every screen behind the auth gate that renders a settled library. */
const AUTH_SCREENS: Screen[] = [
  {
    name: 'home',
    path: '/',
    settle: async (page) => {
      await expect(page.getByRole('heading', { level: 1 })).toHaveText(
        /Good (morning|afternoon|evening)/,
        { timeout: SETTLE_TIMEOUT },
      );
    },
  },
  {
    name: 'search (empty)',
    path: '/search',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Search', exact: true })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'browse',
    path: '/genres',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Browse' })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'playlists',
    path: '/playlists',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Playlists' })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'downloads',
    path: '/downloads',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Downloads' })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'album detail',
    path: '/album/al-tidal',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: /Tidal Rooms/ })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'artist detail',
    path: '/artist/ar-aurora',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: /Aurora Vale/ })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'settings',
    path: '/settings',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    // The folder browser is the one screen whose content is fetched from the
    // server rather than the library, so it is also the one that can render a
    // *different* set of rows (folders are links, songs are rows) — worth a scan
    // at both viewports rather than an assumption.
    name: 'folders (root)',
    path: '/folders',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Folders', exact: true })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
];

/**
 * The long tail. These render at both viewports too, but they are the screens
 * with the most markup per test, so they run at desktop only — the phone layout
 * of the shell is what differs (rail vs bottom nav), and the shell is covered at
 * both. Each one was added because it carries the *same* component that failed
 * elsewhere: the track page repeats the album page's action row, the playlist
 * and genre pages repeat the album card grid.
 */
const LONG_TAIL_SCREENS: Screen[] = [
  {
    name: 'genre detail',
    path: '/genres/Jazz',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Jazz', exact: true })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'track detail',
    path: '/track/tr-tidal-1',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Breakwater' })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'playlist detail',
    path: '/playlist/pl-roadtrip',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Road Trip Mix' })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    name: 'queue (empty)',
    path: '/queue',
    settle: async (page) => {
      await expect(page.getByText('Queue is empty')).toBeVisible({ timeout: SETTLE_TIMEOUT });
    },
  },
  {
    name: 'diagnostics',
    path: '/diagnostics',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Diagnostics' })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
  {
    // A folder listing mixes an anchor row with the same TrackRow the album page
    // uses, which is exactly the arrangement worth checking at desktop (the
    // shell — rail vs dock — is what changes on a phone, and /folders covers it).
    name: 'folder detail',
    path: '/folders/al-tidal',
    settle: async (page) => {
      await expect(page.getByRole('heading', { name: 'Tidal Rooms', exact: true })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
    },
  },
];

/**
 * The phone layout is not a narrow desktop: the rail becomes a bottom nav and
 * the tables become cards, so the interactive surface genuinely differs. Sweep
 * the shell screens at both viewports; the cost is a page load, and the failure
 * mode of a one-viewport gate is an accessibility bug on the device most users
 * hold.
 */
test.describe('a11y — signed out', () => {
  test.use({ tauriMock: { authenticated: false } });

  for (const [viewportName, size] of VIEWPORT_LIST) {
    for (const screen of PUBLIC_SCREENS) {
      test(`${viewportName}: ${screen.name}`, async ({ page }) => {
        await page.setViewportSize(size);
        await page.goto(screen.path);
        await screen.settle(page);
        await expectNoViolations(page, `${viewportName} ${screen.name}`);
      });
    }
  }
});

test.describe('a11y — signed in', () => {
  test.use({ tauriMock: { authenticated: true } });

  for (const screen of LONG_TAIL_SCREENS) {
    test(`desktop: ${screen.name}`, async ({ page }) => {
      await page.setViewportSize(DESKTOP_VIEWPORT);
      await page.goto(screen.path);
      await screen.settle(page);
      await expectNoViolations(page, `desktop ${screen.name}`);
    });
  }

  for (const [viewportName, size] of VIEWPORT_LIST) {
    for (const screen of AUTH_SCREENS) {
      test(`${viewportName}: ${screen.name}`, async ({ page }) => {
        await page.setViewportSize(size);
        await page.goto(screen.path);
        await screen.settle(page);
        await expectNoViolations(page, `${viewportName} ${screen.name}`);
      });
    }

    test(`${viewportName}: search with results`, async ({ page }) => {
      await page.setViewportSize(size);
      await page.goto('/search');
      const input = page.getByLabel('Search library');
      await expect(input).toBeVisible({ timeout: SETTLE_TIMEOUT });
      await input.fill('harbor');
      // Result rows are the interesting markup (per-row play buttons, links).
      await expect(page.getByRole('button', { name: 'Play Sodium Light' })).toBeVisible({
        timeout: SETTLE_TIMEOUT,
      });
      await expectNoViolations(page, `${viewportName} search (results)`);
    });

    test(`${viewportName}: full player overlay`, async ({ page }) => {
      await page.setViewportSize(size);
      await page.goto('/album/al-tidal');

      // Start a track so the dock renders with a live "Open full player".
      const play = page.getByRole('button', { name: 'Play Slow Tide' }).first();
      await expect(play).toBeVisible({ timeout: SETTLE_TIMEOUT });
      await play.click();

      const expand = page.locator('[aria-label="Open full player"]').first();
      await expect(expand).toBeVisible({ timeout: SETTLE_TIMEOUT });
      await expand.click();

      // The overlay is a modal dialog; scan it while it is open, because a
      // `role="dialog"` that traps focus or hides the page is exactly the kind
      // of thing axe checks and a screenshot never will.
      await expect(page.getByRole('dialog')).toBeVisible({ timeout: SETTLE_TIMEOUT });
      await expectNoViolations(page, `${viewportName} full player`);
    });
  }
});
