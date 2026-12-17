import { test, expect } from './fixtures/test';

/**
 * Folder browsing — the only browse surface answered by the *server* rather than
 * the synced library.
 *
 * The shim builds its tree from the same fixtures the rest of e2e uses (root =
 * artists, an artist id = its albums, an album id = its songs), which is how
 * Navidrome answers `getIndexes` + `getMusicDirectory`. So these tests walk a
 * real path rather than a stub, and the ordering claim they make (a folder keeps
 * the server's order) is checked against fixture data whose titles are *not* in
 * the same order as their tracks.
 */
test.describe('Folder browsing', () => {
  test.use({ tauriMock: { authenticated: true } });

  const main = (page: import('@playwright/test').Page) => page.getByRole('main');

  test('lists the server tree and walks down to an album', async ({ page }) => {
    await page.goto('/folders');
    const root = main(page);

    // The name comes from Rust, and the copy says what this view is: the tree as
    // the server stores it, not as the library is tagged.
    await expect(root.getByRole('heading', { name: 'Folders', exact: true })).toBeVisible();
    await expect(root.getByText(/the library as it is stored, not as it is tagged/)).toBeVisible();

    await root.getByRole('link', { name: 'Aurora Vale', exact: true }).click();
    await expect(page).toHaveURL(/\/folders\/ar-aurora$/);
    await expect(root.getByRole('heading', { name: 'Aurora Vale', exact: true })).toBeVisible();

    await root.getByRole('link', { name: 'Tidal Rooms', exact: true }).click();
    await expect(page).toHaveURL(/\/folders\/al-tidal$/);
    await expect(root.getByRole('heading', { name: 'Tidal Rooms', exact: true })).toBeVisible();
    await expect(root.getByText('5 songs')).toBeVisible();
    // A song row is the same playable row the album page renders.
    await expect(root.getByRole('button', { name: /^Play Breakwater/ })).toBeVisible();
  });

  test('Play N starts at the first row and keeps the server order', async ({ page }) => {
    await page.goto('/folders/al-tidal');

    // "Play 5", not "Play Breakwater": the folder plays as a list, in disc order.
    await main(page).getByRole('button', { name: 'Play 5', exact: true }).click();

    await expect(page.locator('[aria-label^="Open full player"]')).toBeVisible();
    const region = page.getByRole('status').filter({ hasText: 'Now playing:' });
    await expect(region).toContainText('Now playing: Breakwater');
  });

  test('a folder row navigates and a song row plays', async ({ page }) => {
    await page.goto('/folders/ar-aurora');

    const albumRow = main(page).getByRole('link', { name: 'Glass Hours', exact: true });
    await expect(albumRow).toHaveAttribute('href', '/folders/al-glass');
    // Folders carry no play control of their own; only songs do.
    await expect(albumRow.getByRole('button')).toHaveCount(0);

    await albumRow.click();
    await expect(page).toHaveURL(/\/folders\/al-glass$/);
    await expect(
      main(page).getByRole('heading', { name: 'Glass Hours', exact: true }),
    ).toBeVisible();
  });

  test('an id the server does not know is an empty folder, not an error', async ({ page }) => {
    await page.goto('/folders/not-a-real-folder');

    await expect(page.getByText('Nothing in this folder')).toBeVisible();
    await expect(page.getByRole('alert')).toHaveCount(0);
  });

  test('the sidebar reaches it, and Browse links it for the phone dock', async ({ page }) => {
    await page.goto('/folders');
    await expect(
      page.locator('aside').getByRole('link', { name: 'Folders', exact: true }),
    ).toHaveCount(1);

    // The mobile dock is capped at six destinations, so the Browse hub carries
    // the link that a phone user needs.
    await page.goto('/genres');
    await page.getByRole('link', { name: 'Browse by folder' }).click();
    await expect(page).toHaveURL(/\/folders$/);
    await expect(main(page).getByRole('heading', { name: 'Folders', exact: true })).toBeVisible();
  });
});
