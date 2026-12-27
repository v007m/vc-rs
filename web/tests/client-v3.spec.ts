import { expect, test, type Page } from '@playwright/test';
import { requiresVcUi } from './support';
import { startVcUi } from './vcui';

requiresVcUi();

/** The mock server the seed project's `mockUrl` names. */
const MOCK = 'http://127.0.0.1:18080';

/** Save as… writes an api file, so those tests get their own `vc ui` over a fresh seed copy. */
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

/** The tab strip's tabs, by the title each shows. */
async function openTabs(page: Page): Promise<string[]> {
  const strip = page.getByRole('navigation', { name: 'Open requests' });
  return strip.locator('.ot-open .title').allTextContents();
}

/** Opens a new request tab with ⌥T, as a browser takes it (D1701), and types its URL. */
async function newRequest(page: Page, url: string): Promise<void> {
  // The chords listen once the Client has drawn its sidebar.
  await expect(page.getByRole('tree', { name: 'Collections' })).toBeVisible();
  await page.keyboard.press('Alt+KeyT');
  await page.getByRole('textbox', { name: 'URL' }).fill(url);
}

test('switches the request and the response sub-tabs of an api', async ({ page }) => {
  await page.goto('/client');
  await page
    .getByRole('tree', { name: 'Collections' })
    .getByRole('treeitem', { name: 'Create a user' })
    .click();
  const request = page.getByRole('tablist', { name: 'Request' });
  await request.getByRole('tab', { name: /^Headers/ }).click();
  await expect(page.getByRole('table', { name: 'Headers' })).toBeVisible();
  await request.getByRole('tab', { name: /^Body/ }).click();
  await expect(page.getByRole('group', { name: 'Body' })).toBeVisible();
  await request.getByRole('tab', { name: /^Auth/ }).click();
  await expect(page.getByRole('combobox', { name: 'Auth' })).toBeVisible();
  await request.getByRole('tab', { name: /^Checks/ }).click();
  await expect(page.getByRole('list', { name: 'Api checks' })).toContainText('status');

  await page.getByRole('button', { name: 'Send', exact: true }).click();
  const response = page.getByRole('region', { name: 'Response' });
  await expect(response.getByText(/^201\b/)).toBeVisible({ timeout: 15_000 });
  // The checks' verdict shows once, in its chip, not again as the engine's words (D1725).
  await expect(response.getByText('checks pass', { exact: true })).toBeVisible();
  await expect(response.getByText(/api expect/)).toHaveCount(0);
  const tabs = response.getByRole('tablist', { name: 'Response' });
  await expect(tabs.getByRole('tab', { name: 'Body', selected: true })).toBeVisible();
  await expect(response.getByRole('group', { name: 'Body view' })).toBeVisible();
  await tabs.getByRole('tab', { name: /^Headers/ }).click();
  await expect(response.getByRole('table', { name: 'Response headers' })).toBeVisible();
  await tabs.getByRole('tab', { name: /^Cookies/ }).click();
  await expect(response.getByText(/keeps no cookie jar/)).toBeVisible();
  await tabs.getByRole('tab', { name: 'Timeline' }).click();
  await expect(response.getByLabel('vc output')).toContainText('201 Created');
  await tabs.getByRole('tab', { name: /^Checks 1\/1/ }).click();
  await expect(response.getByRole('list', { name: 'Checks' })).toContainText(/status\s+held/);
});

test('opens tabs with ⌥T, closes them with ⌥W, and keeps them over a reload without credentials', async ({
  page,
}) => {
  await page.goto('/client');
  await page
    .getByRole('tree', { name: 'Collections' })
    .getByRole('treeitem', { name: 'List users' })
    .click();
  await newRequest(page, `${MOCK}/users`);
  await page
    .getByRole('tablist', { name: 'Request' })
    .getByRole('tab', { name: /^Headers/ })
    .click();
  const headers = page.getByRole('table', { name: 'Headers' });
  for (const [name, value] of [
    ['Authorization', 'Bearer e2e-not-a-real-token'],
    ['X-Trace', 'kept-value'],
  ] as const) {
    await page.getByRole('button', { name: 'Add Header' }).click();
    await headers.getByRole('textbox', { name: 'Header name' }).last().fill(name);
    await headers.getByRole('textbox', { name: `${name} value` }).fill(value);
  }
  await expect.poll(() => openTabs(page)).toEqual(['List users', 'Untitled request']);

  await page.reload();
  await expect.poll(() => openTabs(page)).toEqual(['List users', 'Untitled request']);
  const kept = await page.evaluate(() => JSON.stringify({ ...localStorage }));
  expect(kept).toContain('kept-value');
  expect(kept).not.toContain('e2e-not-a-real-token');
  await page
    .getByRole('tablist', { name: 'Request' })
    .getByRole('tab', { name: /^Headers/ })
    .click();
  await expect(page.getByRole('textbox', { name: 'X-Trace value' })).toHaveValue('kept-value');
  await expect(page.getByRole('textbox', { name: 'Authorization value' })).toHaveValue('');

  await page
    .getByRole('navigation', { name: 'Open requests' })
    .getByRole('button', { name: 'GET List users' })
    .click();
  await page.keyboard.press('Alt+KeyW');
  await expect.poll(() => openTabs(page)).toEqual(['Untitled request']);
  // A scratch tab is never dirty (it has no file), so its × closes it without asking.
  await page.getByRole('button', { name: 'Close Untitled request' }).click();
  await expect.poll(() => openTabs(page)).toEqual([]);
});

solo('saves a new request as an api into the collection for its host', async ({ page }) => {
  await page.goto('/client');
  await newRequest(page, `${MOCK}/users/search?name=ada`);
  await page.getByRole('button', { name: 'More save options' }).click();
  await page.getByRole('menuitem', { name: /^Save as…/ }).click();
  const dialog = page.getByRole('dialog', { name: 'Save as api' });
  await dialog.getByRole('button', { name: 'Preview' }).click();
  await expect(dialog.getByText(/→ users \(existing\)/)).toBeVisible();
  await expect(dialog.getByRole('list', { name: 'Changes' })).toContainText(
    'services/users/users.api.yaml',
  );
  await dialog.getByRole('button', { name: 'Write files' }).click();
  await expect(dialog).toBeHidden();
  const users = page
    .getByRole('tree', { name: 'Collections' })
    .getByRole('treeitem', { name: /^users/ });
  await expect(users.getByRole('treeitem')).toHaveCount(6);
  await expect(users.getByRole('treeitem', { name: 'List search' })).toBeVisible();
});

solo('saves a request to a host with no api file into a new collection', async ({ page }) => {
  await page.goto('/client');
  await newRequest(page, 'http://localhost:18080/users');
  // ⌘S on a new request is Save as… (§3.3).
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+KeyS' : 'Control+KeyS');
  const dialog = page.getByRole('dialog', { name: 'Save as api' });
  await dialog.getByRole('button', { name: 'Preview' }).click();
  const changes = dialog.getByRole('list', { name: 'Changes' });
  await expect(dialog.getByText('localhost:18080 → localhost (new)')).toBeVisible();
  await expect(changes).toContainText('services/localhost/localhost.api.yaml new');
  await expect(changes).not.toContainText('services/users/users.api.yaml');
  await dialog.getByRole('button', { name: 'Write files' }).click();
  await expect(dialog).toBeHidden();
  const collections = page.getByRole('tree', { name: 'Collections' });
  await expect(collections.getByRole('treeitem', { level: 1 })).toHaveCount(2);
  await expect(collections.getByRole('treeitem', { name: /^localhost/, level: 1 })).toBeVisible();
});
