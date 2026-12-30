import { expect, test } from '@playwright/test';
import { requiresVcUi } from './support';
import { startVcUi } from './vcui';

requiresVcUi();

/** Manage environments writes the config, so it gets its own `vc ui` over a fresh seed copy. */
const solo = test.extend({
  page: async ({ browser }, use) => {
    const vcUi = await startVcUi('0');
    try {
      const context = await browser.newContext({ baseURL: vcUi.origin });
      const page = await context.newPage();
      await page.goto(vcUi.printed.launchUrl);
      await use(page);
      await context.close();
    } finally {
      await vcUi.stop();
    }
  },
});

test('opens the environment picker with the profile, its vars and the merged config', async ({
  page,
}) => {
  await page.goto('/client');
  await page.getByRole('button', { name: /^Env/ }).click();
  const picker = page.getByRole('dialog', { name: 'Environment' });
  await expect(picker.getByRole('option', { name: /dev/, selected: true })).toBeVisible();
  await expect(picker.getByRole('row', { name: /mockUrl/ })).toContainText('config');
  await picker.getByRole('button', { name: 'Explain merged config' }).click();
  const merged = page.getByRole('dialog', { name: 'Merged config · dev' });
  await expect(merged.getByRole('row', { name: /vars\.mockUrl/ })).toBeVisible();
});

solo('adds an environment in Manage environments and picks it', async ({ page }) => {
  await page.goto('/client');
  // The page loads before the app mounts; a chord pressed before then reaches no listener.
  await expect(page.getByRole('button', { name: /^Env/ })).toBeVisible();
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+e' : 'Control+e');
  const picker = page.getByRole('dialog', { name: 'Environment' });
  await picker.getByRole('button', { name: 'Manage environments…' }).click();
  const grid = page.getByRole('dialog', { name: 'Manage environments' });
  await grid.getByRole('button', { name: 'Add environment' }).click();
  await grid.getByRole('textbox', { name: 'Name of the new environment' }).fill('staging');
  await grid.getByRole('button', { name: 'Save' }).click();
  await expect(grid.getByRole('status')).toContainText('Saved.');
  await grid.getByRole('button', { name: 'Close' }).last().click();
  await picker.getByRole('option', { name: /staging/ }).click();
  await expect(page.getByRole('button', { name: /^Env/ })).toContainText('staging');
});
