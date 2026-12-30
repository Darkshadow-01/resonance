import { test, expect, type Page } from '@playwright/test';

async function signInDemo(page: Page): Promise<void> {
  await page.goto('/login');
  await page.getByRole('button', { name: 'Open demo library' }).click();
  await expect(page).toHaveURL('/');
}

test('desktop navigation, keyboard tabs and focus states', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await signInDemo(page);

  const sidebar = page.locator('aside[aria-label="Library navigation"]');
  const mainNav = sidebar.locator('nav[aria-label="Main navigation"]');

  // Search is a first-class destination in the desktop rail.
  await expect(mainNav.locator('a[href="/search"]')).toBeVisible();
  await expect(mainNav.locator('a[href="/search"]')).toHaveAccessibleName('Search');

  // The skip link is keyboard reachable and renders the shared focus ring.
  const skip = page.getByRole('link', { name: 'Skip to content' });
  await skip.focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Shift+Tab');
  await expect(skip).toBeFocused();
  await expect(skip).toBeVisible();
  const outline = await skip.evaluate((el) => {
    const style = getComputedStyle(el);
    return { style: style.outlineStyle, width: parseFloat(style.outlineWidth) };
  });
  expect(outline.style).not.toBe('none');
  expect(outline.width).toBeGreaterThanOrEqual(2);

  // Tabs expose Arrow/Home/End navigation with roving tabindex.
  const tablist = page.getByRole('tablist', { name: 'Home sections' });
  const discover = tablist.getByRole('tab', { name: 'Discover' });
  const albums = tablist.getByRole('tab', { name: 'Albums' });
  const favorites = tablist.getByRole('tab', { name: 'Favorites' });
  await expect(discover).toHaveAttribute('aria-selected', 'true');
  await expect(discover).toHaveAttribute('tabindex', '0');
  await expect(albums).toHaveAttribute('tabindex', '-1');
  await discover.focus();
  await page.keyboard.press('ArrowRight');
  await expect(albums).toBeFocused();
  await expect(albums).toHaveAttribute('aria-selected', 'true');
  await expect(albums).toHaveAttribute('aria-controls', 'home-panel-albums');
  await expect(page.getByRole('tabpanel', { name: 'Albums' })).toBeVisible();
  await expect(page).toHaveURL(/\?tab=albums/);
  await page.keyboard.press('End');
  await expect(favorites).toBeFocused();
  await expect(favorites).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('tabpanel', { name: 'Favorites' })).toBeVisible();
  await page.keyboard.press('Home');
  await expect(discover).toBeFocused();
  await expect(discover).toHaveAttribute('aria-selected', 'true');

  // Command palette opens and closes from the keyboard.
  await page.keyboard.press('Control+K');
  await expect(page.getByRole('dialog', { name: 'Command palette' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Command palette' })).toHaveCount(0);

  // Search filters are an accessible group and Settings sections are navigable.
  await mainNav.locator('a[href="/search"]').click();
  await expect(page).toHaveURL(/\/search$/);
  await expect(page.getByRole('group', { name: 'Library filters' })).toBeVisible();
  await expect(page.getByRole('searchbox', { name: 'Search library' })).toBeVisible();

  await sidebar.locator('a[href="/settings"]').click();
  const settingsNav = page.getByRole('navigation', { name: 'Settings sections' });
  await expect(settingsNav.getByRole('link', { name: 'Playback' })).toBeVisible();
  await settingsNav.getByRole('link', { name: 'Playback' }).click();
  await expect(page.getByRole('heading', { level: 2, name: 'Playback' })).toBeVisible();
});

test('collapsed desktop rail keeps accessible labels and navigation', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await signInDemo(page);

  const sidebar = page.locator('aside[aria-label="Library navigation"]');
  await expect(sidebar).toBeVisible();
  await sidebar.getByRole('button', { name: 'Collapse sidebar' }).click();
  await expect(sidebar.getByRole('button', { name: 'Expand sidebar' })).toBeVisible();

  await expect
    .poll(async () => (await sidebar.boundingBox())?.width ?? 999)
    .toBeLessThan(100);
  await expect(sidebar.getByRole('link', { name: 'Search' })).toBeVisible();
  await expect(sidebar.getByRole('link', { name: 'Library' })).toBeVisible();
  await expect(sidebar.getByRole('link', { name: 'Downloads' })).toBeVisible();
  await expect(sidebar.getByRole('link', { name: 'Settings' })).toBeVisible();

  await sidebar.getByRole('link', { name: 'Downloads' }).click();
  await expect(page).toHaveURL(/\/downloads$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Downloads' })).toBeVisible();
});

test('desktop window sizes keep core surfaces usable without horizontal overflow', async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  await signInDemo(page);

  const surfaces: Array<[string, string]> = [
    ['/', 'Listen Now'],
    ['/library', 'Library'],
    ['/search', 'What are you in the mood for?'],
    ['/playlists', 'Playlists'],
    ['/downloads', 'Downloads'],
    ['/settings', 'Settings'],
  ];

  for (const [width, height] of [
    [1024, 768],
    [1280, 800],
    [1440, 900],
  ] as const) {
    await page.setViewportSize({ width, height });
    for (const [path, heading] of surfaces) {
      await page.goto(path);
      await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
      const overflow = await page.evaluate(() => {
        const main = document.querySelector('main');
        return {
          document: document.documentElement.scrollWidth,
          viewport: window.innerWidth,
          mainScroll: main?.scrollWidth ?? 0,
          mainClient: main?.clientWidth ?? 0,
        };
      });
      expect(overflow.document, `${path} at ${width}px document overflow`).toBeLessThanOrEqual(
        overflow.viewport,
      );
      expect(overflow.mainScroll, `${path} at ${width}px main overflow`).toBeLessThanOrEqual(
        overflow.mainClient,
      );

      if (width >= 1100) {
        await expect(
          page.locator('aside[aria-label="Library navigation"]'),
          `${path} at ${width}px desktop rail`,
        ).toBeVisible();
      } else {
        await expect(
          page.getByRole('navigation', { name: 'Main navigation' }),
          `${path} at ${width}px tablet navigation`,
        ).toBeVisible();
      }
    }
  }
});
