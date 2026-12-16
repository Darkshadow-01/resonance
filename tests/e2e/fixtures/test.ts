import { test as base, expect, type Page } from '@playwright/test';
import { buildShimInitScript } from './shim';
import { installNetworkPolicy } from './network';

export { expect };

export const DESKTOP_VIEWPORT = { width: 1280, height: 720 } as const;
export const PHONE_VIEWPORT = { width: 390, height: 844 } as const;
export type ViewportName = 'desktop' | 'phone';

export const VIEWPORTS: Record<ViewportName, { width: number; height: number }> = {
  desktop: DESKTOP_VIEWPORT,
  phone: PHONE_VIEWPORT,
};

export const VIEWPORT_LIST: Array<[ViewportName, { width: number; height: number }]> = [
  ['desktop', VIEWPORTS.desktop],
  ['phone', VIEWPORTS.phone],
];

export interface TauriMockOptions {
  /** Seed the shim's secure storage with the demo server (i.e. signed in). */
  authenticated: boolean;
  /**
   * Ticket 45 — make `start_sync` emit progress and then hang, so a sync in
   * flight can be photographed. Off by default; see `ShimConfig`.
   */
  syncNeverCompletes?: boolean;
  /** Make the native engine refuse to start, forcing the HTML fallback. */
  engineUnavailable?: boolean;
}

type TestFixtures = {
  /** Option fixture — override with `test.use({ tauriMock: { authenticated: false } })`. */
  tauriMock: TauriMockOptions;
  /** Every URL the network policy refused (must stay empty: no test reaches the internet). */
  blockedRequests: string[];
  /** Console `error` entries (and uncaught page errors) seen during the test. */
  consoleErrors: string[];
  /**
   * Write `evidence/screenshots/<name>.png` (durable, gitignored, uploaded as
   * a CI artifact) *and* `test-results/screenshots/<name>.png` (inlined in the
   * HTML report). `name` is the caller's — no suffix is added.
   */
  captureEvidence: (name: string) => Promise<void>;
  /**
   * `captureEvidence` under `<name>-<viewport>`. Named `captureScreenshot`
   * (not `screenshot`) because Playwright already ships a worker-scoped
   * option fixture called `screenshot`.
   */
  captureScreenshot: (name: string, viewport: ViewportName) => Promise<void>;
};

/** Console noise produced *by our own* network policy — never an app defect. */
const POLICY_NOISE = [/net::ERR_BLOCKED_BY_CLIENT/];

export function appConsoleErrors(consoleErrors: string[]): string[] {
  return consoleErrors.filter((text) => !POLICY_NOISE.some((pattern) => pattern.test(text)));
}

/** Assert the app logged nothing to the console at `error` level. */
export function expectNoAppConsoleErrors(consoleErrors: string[]): void {
  expect(
    appConsoleErrors(consoleErrors),
    'console errors (policy-blocked requests filtered out)',
  ).toEqual([]);
}

/** Assert the network policy blocked nothing the app actually asked for. */
export function expectNoBlockedRequests(blockedRequests: string[]): void {
  expect(blockedRequests, 'requests refused by the network policy').toEqual([]);
}

async function settleImages(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const images = [...document.querySelectorAll('img')];
    images.forEach((img) => {
      img.loading = 'eager';
    });
    await Promise.all(
      images.map((img) =>
        img.complete
          ? Promise.resolve()
          : new Promise<void>((resolve) => {
              img.addEventListener('load', () => resolve(), { once: true });
              img.addEventListener('error', () => resolve(), { once: true });
            }),
      ),
    );
    await document.fonts.ready;
  });
}

type ShimGlobals = { __TAURI_SHIM__?: { unmatchedCommands: string[] } };

async function readUnmatchedCommands(page: Page): Promise<string[]> {
  try {
    return await page.evaluate(() => [
      ...((window as unknown as ShimGlobals).__TAURI_SHIM__?.unmatchedCommands ?? []),
    ]);
  } catch {
    // Page navigated away / closed before teardown — nothing to report.
    return [];
  }
}

// Only *test*-scoped fixtures are declared here — the second `extend` type
// argument (worker fixtures) stays at its `{}` default. Passing
// `Record<string, never>` there used to make `keyof W` collapse to `string`,
// which turned Playwright's `Fixtures` mapped types into a catch-all index
// signature that every `tauriMock` value failed to satisfy.
export const test = base.extend<TestFixtures>({
  tauriMock: [{ authenticated: true }, { option: true }],

  // Both fixtures below depend on nothing, and `{}` is the *only* pattern that
  // says so: Playwright reads a fixture's dependencies by parsing `fn.toString()`
  // and taking the first parameter (playwright/lib/common/index.js,
  // `innerFixtureParameterNames`). That parser hard-errors on a named parameter
  // ("First argument must use the object destructuring pattern") and hard-errors
  // on a rest property (`Rest property "..." is not supported`), while ESLint's
  // `no-empty-pattern` requires a non-empty pattern. The two rules are mutually
  // exclusive here, so the empty pattern stays and the lint rule is suppressed
  // on exactly these two lines — not globally.
  // eslint-disable-next-line no-empty-pattern
  blockedRequests: async ({}, use) => {
    await use([]);
  },

  // eslint-disable-next-line no-empty-pattern -- same argument as the comment above.
  consoleErrors: async ({}, use) => {
    const errors: string[] = [];
    await use(errors);
  },

  // The suite's foundation: shim first (it must exist before any page script
  // runs), then the network policy (it must exist before any request flies).
  page: async ({ page, tauriMock, blockedRequests, consoleErrors }, use) => {
    await page.addInitScript({ content: buildShimInitScript(tauriMock) });
    await installNetworkPolicy(page, blockedRequests);
    page.on('console', (message) => {
      if (message.type() === 'error') consoleErrors.push(message.text());
    });
    page.on('pageerror', (error) => consoleErrors.push(`pageerror: ${error.message}`));
    await use(page);
  },

  captureEvidence: async ({ page }, use) => {
    await use(async (name: string) => {
      await settleImages(page);
      // `animations: 'disabled'` fast-forwards finite CSS animations/transitions
      // to their end state, so a `.stagger-*` reveal is never captured mid-fade;
      // `caret: 'hide'` keeps a focused input from flashing a caret into evidence.
      //
      // Ticket 45 — the path is durable: `evidence/` (repo-relative, gitignored)
      // survives across runs and is uploaded as a CI artifact by the e2e job.
      // `test-results/` is wiped by every Playwright run, so it cannot hold
      // evidence. Both are written: the HTML report keeps its inline shots.
      await page.screenshot({
        path: `evidence/screenshots/${name}.png`,
        animations: 'disabled',
        caret: 'hide',
      });
      await page.screenshot({
        path: `test-results/screenshots/${name}.png`,
        animations: 'disabled',
        caret: 'hide',
      });
    });
  },

  captureScreenshot: async ({ captureEvidence }, use) => {
    await use((name: string, viewport: ViewportName) => captureEvidence(`${name}-${viewport}`));
  },
});

/**
 * Applies to *every* test that imports this `test`: a command the app sends
 * over IPC without a fixture handler is a hole in the mock, and a hole in the
 * mock makes every downstream assertion fiction. Fail loudly, with the list.
 */
test.afterEach(async ({ page }) => {
  const unmatched = await readUnmatchedCommands(page);
  expect(unmatched, 'IPC commands with no fixture handler (see fixtures/shim.ts)').toEqual([]);
});
