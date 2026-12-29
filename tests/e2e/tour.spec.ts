import { test, expect, type Locator, type Page } from '@playwright/test';

async function signInDemo(page: Page): Promise<void> {
  await page.goto('/login');
  await page.getByRole('button', { name: 'Open demo library' }).click();
  await expect(page).toHaveURL('/');
}

async function completeDemoOnboarding(page: Page): Promise<void> {
  await page.goto('/');
  await expect(page).toHaveURL('/onboarding');
  await page.getByRole('button', { name: 'Open demo library' }).click();
  await expect(page.getByText('Sync complete — library is ready')).toBeVisible();
  await page.getByRole('button', { name: 'Finish setup' }).click();
  await expect(page).toHaveURL('/');
}

async function expectSpotlightOverlaps(page: Page, target: Locator): Promise<void> {
  await expect(page.getByTestId('tour-spotlight')).toBeVisible();
  await expect
    .poll(async () => {
      const spotlight = await page.getByTestId('tour-spotlight').boundingBox();
      const box = await target.boundingBox();
      if (!spotlight || !box) return false;
      return (
        spotlight.x <= box.x + box.width &&
        spotlight.x + spotlight.width >= box.x &&
        spotlight.y <= box.y + box.height &&
        spotlight.y + spotlight.height >= box.y
      );
    })
    .toBe(true);
}

async function readTourState(page: Page): Promise<{ status?: string; stepIndex?: number }> {
  return await page.evaluate(
    () =>
      JSON.parse(localStorage.getItem('resonance.tour') ?? '{}') as {
        status?: string;
        stepIndex?: number;
      },
  );
}

test('onboarding completion launches the tour and advances on real actions', async ({ page }) => {
  await completeDemoOnboarding(page);

  const card = page.getByTestId('tour-coachmark');
  await expect(card).toBeVisible();
  await expect(card).toHaveAttribute('data-step', 'library');
  await expect(page.getByText('Step 1 of 5')).toBeVisible();

  const libraryLink = page.locator('[data-tour="nav-library"]');
  await expectSpotlightOverlaps(page, libraryLink);
  await libraryLink.click();
  await expect(page).toHaveURL(/\/library$/);
  await expect(card).toHaveAttribute('data-step', 'navigation');

  const homeLink = page.locator('[data-tour="nav-home"]');
  await expectSpotlightOverlaps(page, homeLink);
  await homeLink.click();
  await expect(page).toHaveURL('/');
  await expect(card).toHaveAttribute('data-step', 'player');

  const playAlbum = page.locator('[data-tour="play-album"]');
  await expect(playAlbum).toBeVisible();
  await expect(page.getByTestId('tour-prompt')).toContainText('Play album');
  await expectSpotlightOverlaps(page, playAlbum);
  await playAlbum.click();
  await expect(card).toHaveAttribute('data-step', 'queue');

  const queueLink = page.locator('[data-tour="nav-queue"]');
  await expectSpotlightOverlaps(page, queueLink);
  await queueLink.click();
  await expect(page).toHaveURL(/\/queue$/);
  await expect(card).toHaveAttribute('data-step', 'settings');

  const settingsLink = page.locator('[data-tour="nav-settings"]');
  await expectSpotlightOverlaps(page, settingsLink);
  await settingsLink.click();
  await expect(page).toHaveURL(/\/settings$/);
  await expect(card).toHaveCount(0);
  expect(await readTourState(page)).toEqual({ status: 'completed', stepIndex: 4 });

  const onboarding = await page.evaluate(
    () =>
      JSON.parse(localStorage.getItem('resonance.onboarding') ?? '{}') as { tourPending?: boolean },
  );
  expect(onboarding.tourPending).toBe(false);

  // Settings replay works even after onboarding is already completed.
  await page.getByRole('button', { name: 'Replay tour' }).click();
  await expect(card).toHaveAttribute('data-step', 'library');
  await expect(page.getByText('Step 1 of 5')).toBeVisible();
});

test('pause, resume, skip and replay persist tour progress across reloads', async ({ page }) => {
  await signInDemo(page);
  // Replaying the tour must not depend on onboarding state existing.
  await page.evaluate(() => localStorage.removeItem('resonance.onboarding'));
  await page.goto('/settings');
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();

  await page.getByRole('button', { name: 'Replay tour' }).click();
  const card = page.getByTestId('tour-coachmark');
  await expect(card).toHaveAttribute('data-step', 'library');

  // Explicit continue advances without leaving the page.
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(card).toHaveAttribute('data-step', 'navigation');

  // Pause persists across reload and resumes at the same step.
  await page.getByRole('button', { name: 'Pause' }).click();
  await expect(page.getByTestId('tour-paused')).toBeVisible();
  await expect(page.getByText(/Paused at step 2 of 5/)).toBeVisible();
  await page.reload();
  await expect(page.getByTestId('tour-paused')).toBeVisible();
  await expect(page.getByText(/Paused at step 2 of 5/)).toBeVisible();
  expect(await readTourState(page)).toEqual({ status: 'paused', stepIndex: 1 });

  await page
    .getByTestId('tour-paused')
    .getByRole('button', { name: 'Resume tour' })
    .click();
  await expect(card).toHaveAttribute('data-step', 'navigation');

  // Active progress also survives reload.
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(card).toHaveAttribute('data-step', 'player');
  await page.reload();
  await expect(card).toHaveAttribute('data-step', 'player');

  // Skip hides the tour, preserves progress and stays dismissed on reload.
  await page.getByRole('button', { name: 'Skip tour' }).click();
  await expect(card).toHaveCount(0);
  expect(await readTourState(page)).toEqual({ status: 'skipped', stepIndex: 2 });
  await page.reload();
  await expect(card).toHaveCount(0);
  await expect(page.getByTestId('tour-paused')).toHaveCount(0);

  // Settings can resume the skipped tour at the saved step, and replay resets it.
  await page.goto('/settings');
  await page.getByRole('button', { name: /Resume tour/ }).click();
  await expect(card).toHaveAttribute('data-step', 'player');
  await page.getByRole('button', { name: 'Skip tour' }).click();
  await page.getByRole('button', { name: 'Replay tour' }).click();
  await expect(card).toHaveAttribute('data-step', 'library');
  expect(await readTourState(page)).toEqual({ status: 'active', stepIndex: 0 });
});
