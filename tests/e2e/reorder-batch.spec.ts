import AxeBuilder from '@axe-core/playwright';
import type { Locator, Page } from '@playwright/test';
import {
  DESKTOP_VIEWPORT,
  expect,
  expectNoAppConsoleErrors,
  expectNoBlockedRequests,
  test,
} from './fixtures/test';

/**
 * Browser-gate specs for drag/keyboard reordering and multi-select batch actions
 * on `QueueList.svelte` (`/queue`) and `playlist/[id]` (`/playlist/pl-roadtrip`).
 *
 * UNVERIFIED-IN-CONTAINER: Authored in-container where no Chromium binary is
 * installed; run locally via `npx playwright test tests/e2e/reorder-batch.spec.ts`.
 */

const SETTLE_TIMEOUT = 25_000;
const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'] as const;

type AxeResults = Awaited<ReturnType<InstanceType<typeof AxeBuilder>['analyze']>>;

function formatViolations(violations: AxeResults['violations']): string {
  if (violations.length === 0) return 'no violations';
  return violations
    .map((v) => {
      const shown = v.nodes.slice(0, 4).map((n) => {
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

async function expectNoViolations(page: Page, label: string): Promise<void> {
  await page.addStyleTag({
    content: `*, *::before, *::after {
      animation: none !important;
      transition: none !important;
    }`,
  });

  const results = await new AxeBuilder({ page }).withTags([...WCAG_TAGS]).analyze();
  expect(results.violations.length, `${label}\n${formatViolations(results.violations)}`).toBe(0);
}

async function readTrackOrder(rows: Locator): Promise<string[]> {
  return rows.evaluateAll((nodes) => nodes.map((n) => n.getAttribute('data-track-id') ?? ''));
}

async function expectLiveRegionContract(status: Locator): Promise<void> {
  await expect(status).toHaveAttribute('role', 'status');
  await expect(status).toHaveAttribute('aria-live', 'polite');
  await expect(status).toHaveAttribute('aria-atomic', 'true');
}

test.describe('reorder and batch selection — QueueList and playlist/[id]', () => {
  test.use({ tauriMock: { authenticated: true } });

  test('desktop: QueueList keyboard reorder, Shift+click range select, batch actions, Escape, and axe-core', async ({
    page,
    consoleErrors,
    blockedRequests,
  }) => {
    await page.setViewportSize(DESKTOP_VIEWPORT);

    // Seed the queue via album playback, then navigate client-side so the
    // in-memory Tauri shim queue state persists into /queue.
    await page.goto('/album/al-tidal');
    const playBreakwater = page.getByRole('button', { name: /^Play Breakwater,/ });
    await expect(playBreakwater).toBeVisible({ timeout: SETTLE_TIMEOUT });
    await playBreakwater.click();

    await page
      .getByRole('complementary', { name: 'Library navigation' })
      .getByRole('link', { name: 'Queue', exact: true })
      .click();
    await expect(page.getByRole('heading', { name: 'Queue', exact: true })).toBeVisible({
      timeout: SETTLE_TIMEOUT,
    });

    const list = page.getByRole('list', { name: 'Queue' });
    await expect(list).toBeVisible({ timeout: SETTLE_TIMEOUT });

    const rows = list.getByTestId('queue-row');
    expect(await readTrackOrder(rows)).toEqual([
      'tr-tidal-1',
      'tr-tidal-2',
      'tr-tidal-3',
      'tr-tidal-4',
      'tr-tidal-5',
    ]);

    // First item's Up button stays in tab order with aria-disabled="true".
    await expect(list.getByRole('button', { name: 'Move Breakwater up' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );

    const status = page.getByTestId('queue-reorder-status');
    await expectLiveRegionContract(status);

    // Keyboard reorder via Enter on the accessible chevron fallback.
    const moveSlowTideDown = list.getByRole('button', { name: 'Move Slow Tide down' });
    await moveSlowTideDown.focus();
    await page.keyboard.press('Enter');

    await expect(status).toHaveText('Moved Slow Tide from position 2 to 3 of 5.');
    expect(await readTrackOrder(rows)).toEqual([
      'tr-tidal-1',
      'tr-tidal-3',
      'tr-tidal-2',
      'tr-tidal-4',
      'tr-tidal-5',
    ]);

    // Shift+click range selection across rows 2..4 (Slow Tide .. Tidal Rooms).
    await list.getByRole('checkbox', { name: 'Select Slow Tide' }).click();
    await list
      .getByRole('checkbox', { name: 'Select Tidal Rooms' })
      .click({ modifiers: ['Shift'] });

    const batchBar = page.getByRole('region', { name: 'Queue selection actions' });
    const count = page.getByTestId('queue-selection-count');
    await expect(batchBar).toBeVisible();
    await expect(count).toHaveText('3 selected');
    await expect(list.getByRole('checkbox', { name: 'Select Slow Tide' })).toHaveAttribute(
      'aria-checked',
      'true',
    );
    await expect(list.getByRole('checkbox', { name: 'Select Neap' })).toHaveAttribute(
      'aria-checked',
      'true',
    );
    await expect(list.getByRole('checkbox', { name: 'Select Tidal Rooms' })).toHaveAttribute(
      'aria-checked',
      'true',
    );

    // Batch move to top + aria-live announcement.
    await batchBar.getByRole('button', { name: 'Move selected tracks to top' }).click();
    await expect(status).toHaveText('Moved 3 tracks to top of queue.');
    expect(await readTrackOrder(rows)).toEqual([
      'tr-tidal-2',
      'tr-tidal-4',
      'tr-tidal-5',
      'tr-tidal-1',
      'tr-tidal-3',
    ]);

    // Batch move down one slot + aria-live announcement.
    await batchBar.getByRole('button', { name: 'Move selected tracks down' }).click();
    await expect(status).toHaveText('Moved 3 tracks down.');
    expect(await readTrackOrder(rows)).toEqual([
      'tr-tidal-1',
      'tr-tidal-2',
      'tr-tidal-4',
      'tr-tidal-5',
      'tr-tidal-3',
    ]);

    // Escape inside the list clears active batch selection.
    const firstCheckbox = list.getByRole('checkbox', { name: 'Select Breakwater' });
    await firstCheckbox.focus();
    await page.keyboard.press('Escape');
    await expect(batchBar).not.toBeVisible();

    // Select a single row and remove via batch toolbar + aria-live announcement.
    await list.getByRole('checkbox', { name: 'Select Harbour Glass' }).click();
    await expect(count).toHaveText('1 selected');
    await batchBar.getByRole('button', { name: 'Remove selected tracks from queue' }).click();
    await expect(status).toHaveText('Removed 1 track. 4 tracks remaining.');
    await expect(batchBar).not.toBeVisible();
    expect(await readTrackOrder(rows)).toEqual([
      'tr-tidal-1',
      'tr-tidal-2',
      'tr-tidal-4',
      'tr-tidal-5',
    ]);

    // Re-open the batch toolbar so axe scans the interactive bar + selected rows.
    await list.getByRole('checkbox', { name: 'Select Slow Tide' }).click();
    await list.getByRole('checkbox', { name: 'Select Neap' }).click({ modifiers: ['Shift'] });
    await expect(count).toHaveText('2 selected');
    await expectNoViolations(page, 'desktop QueueList with batch bar');

    expectNoAppConsoleErrors(consoleErrors);
    expectNoBlockedRequests(blockedRequests);
  });

  test('desktop: playlist/[id] keyboard reorder, Shift+click range select, batch actions, Escape, and axe-core', async ({
    page,
    consoleErrors,
    blockedRequests,
  }) => {
    await page.setViewportSize(DESKTOP_VIEWPORT);
    await page.goto('/playlist/pl-roadtrip');

    await expect(page.getByRole('heading', { name: 'Road Trip Mix', exact: true })).toBeVisible({
      timeout: SETTLE_TIMEOUT,
    });

    const list = page.getByRole('list', { name: 'Playlist tracks' });
    await expect(list).toBeVisible({ timeout: SETTLE_TIMEOUT });

    const rows = list.getByTestId('playlist-row');
    expect(await readTrackOrder(rows)).toEqual(['tr-tidal-1', 'tr-harbor-2', 'tr-static-1']);

    const status = page.getByTestId('playlist-reorder-status');
    await expectLiveRegionContract(status);

    // Keyboard reorder via Enter on the desktop chevron control.
    const moveSodiumUp = list.getByRole('button', { name: 'Move Sodium Light up' });
    await moveSodiumUp.focus();
    await page.keyboard.press('Enter');

    await expect(status).toHaveText('Moved Sodium Light from position 2 to 1 of 3.');
    expect(await readTrackOrder(rows)).toEqual(['tr-harbor-2', 'tr-tidal-1', 'tr-static-1']);

    // Shift+click range selection across all 3 rows, then Clear selection.
    await list.getByRole('checkbox', { name: 'Select Sodium Light' }).click();
    await list.getByRole('checkbox', { name: 'Select Bloom' }).click({ modifiers: ['Shift'] });

    const batchBar = page.getByRole('region', { name: 'Playlist selection actions' });
    const count = page.getByTestId('playlist-selection-count');
    const selectAllBtn = page.getByTestId('playlist-select-all');
    await expect(batchBar).toBeVisible();
    await expect(count).toHaveText('3 selected');
    await expect(selectAllBtn).toHaveText('Deselect all');

    await batchBar.getByRole('button', { name: 'Clear selection' }).click();
    await expect(batchBar).not.toBeVisible();

    // Shift+click contiguous range [1..2] (Breakwater + Bloom), then move to top.
    await list.getByRole('checkbox', { name: 'Select Breakwater' }).click();
    await list.getByRole('checkbox', { name: 'Select Bloom' }).click({ modifiers: ['Shift'] });
    await expect(count).toHaveText('2 selected');

    await batchBar.getByRole('button', { name: 'Move selected tracks to top' }).click();
    await expect(status).toHaveText('Moved 2 tracks to top of playlist.');
    expect(await readTrackOrder(rows)).toEqual(['tr-tidal-1', 'tr-static-1', 'tr-harbor-2']);

    // Move selected block back down, then clear with Escape inside the list container.
    await batchBar.getByRole('button', { name: 'Move selected tracks down' }).click();
    await expect(status).toHaveText('Moved 2 tracks down.');
    expect(await readTrackOrder(rows)).toEqual(['tr-harbor-2', 'tr-tidal-1', 'tr-static-1']);

    const breakwaterCheckbox = list.getByRole('checkbox', { name: 'Select Breakwater' });
    await breakwaterCheckbox.focus();
    await page.keyboard.press('Escape');
    await expect(batchBar).not.toBeVisible();

    // Batch remove Sodium Light + aria-live announcement.
    await list.getByRole('checkbox', { name: 'Select Sodium Light' }).click();
    await batchBar.getByRole('button', { name: 'Remove selected tracks from playlist' }).click();
    await expect(status).toHaveText('Removed 1 track. 2 tracks remaining.');
    await expect(batchBar).not.toBeVisible();
    expect(await readTrackOrder(rows)).toEqual(['tr-tidal-1', 'tr-static-1']);

    // Re-open batch toolbar and exercise Select all before running axe-core.
    await list.getByRole('checkbox', { name: 'Select Breakwater' }).click();
    await expect(count).toHaveText('1 selected');
    await expect(selectAllBtn).toHaveText('Select all');
    await selectAllBtn.click();
    await expect(count).toHaveText('2 selected');
    await expectNoViolations(page, 'desktop playlist detail with batch bar');

    expectNoAppConsoleErrors(consoleErrors);
    expectNoBlockedRequests(blockedRequests);
  });
});
