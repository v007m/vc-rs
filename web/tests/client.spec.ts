import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';
import { requiresVcUi, textOf } from './support';
import { startVcUi } from './vcui';

requiresVcUi();

const har = fileURLToPath(new URL('fixtures/har/users-session.har', import.meta.url));

/**
 * A test that writes files gets its own `vc ui` on a port the OS picks, over a fresh copy of the
 * seed project, so the seed the other specs share never changes and a repeat or a retry does not
 * find the test or flow it wrote last time already there.
 */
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

/** Opens the API client on one api of the seed project. */
async function openApi(page: Page, name: string): Promise<void> {
  await page.goto('/client');
  await page.getByRole('tree', { name: 'Collections' }).getByRole('treeitem', { name }).click();
}

/** Opens the flow the HAR import recorded in Tests › Flows (D1693); the seed has no other flow. */
async function openFlow(page: Page): Promise<void> {
  await page.goto('/tests/flows');
  await page
    .getByRole('list', { name: 'Flow tests' })
    .getByRole('button', { name: /^Edit / })
    .click();
}

test('calls an api and shows the status and body', async ({ page }) => {
  await openApi(page, 'List users');
  await page.getByRole('button', { name: 'Send', exact: true }).click();
  const response = page.getByRole('region', { name: 'Response' });
  await expect(response.getByText(/^200\b/)).toBeVisible({ timeout: 15_000 });
  await expect(response.getByRole('tab', { name: 'Body', selected: true })).toBeVisible();
});

test('shows how long each phase of a call took, its checks and what it saved', async ({ page }) => {
  await openApi(page, 'Create a user');
  await page.getByRole('button', { name: 'Send', exact: true }).click();
  const response = page.getByRole('region', { name: 'Response' });
  await expect(response.getByText(/^201\b/)).toBeVisible({ timeout: 15_000 });

  await response.getByRole('tab', { name: 'Timeline' }).click();
  const waterfall = response.getByRole('table', { name: 'Timing waterfall' });
  await expect(waterfall.getByRole('rowheader', { name: 'firstByte' })).toBeVisible();
  await expect(waterfall.getByRole('row', { name: /^total \d/ })).toBeVisible();

  await response.getByRole('tab', { name: /^Checks/ }).click();
  await expect(response.getByRole('list', { name: 'Checks' })).toContainText(/status\s+held/);
  const saved = response.getByRole('table', { name: 'Saved values' });
  await expect(saved.getByRole('rowheader', { name: 'userId' })).toBeVisible();
});

solo('saves a call with a var as a test expecting a body field', async ({ page }) => {
  await openApi(page, 'Create a user');
  await page.getByRole('tab', { name: /^Vars/ }).click();
  await page.getByRole('textbox', { name: 'email' }).fill('grace@example.com');
  await page.getByRole('button', { name: 'Send', exact: true }).click();
  const response = page.getByRole('region', { name: 'Response' });
  await expect(response.getByText(/^201\b/)).toBeVisible({ timeout: 15_000 });

  await page.getByRole('button', { name: 'More save options' }).click();
  await page.getByRole('menuitem', { name: /Save as test/ }).click();
  const dialog = page.getByRole('dialog', { name: 'Save as test' });
  await dialog.getByRole('textbox', { name: 'Test ID' }).fill('users.crud#createsGrace');
  await dialog.getByRole('checkbox', { name: 'body.email' }).check();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(
    page.getByRole('status').filter({ hasText: 'users.crud#createsGrace' }),
  ).toContainText('users.crud#createsGrace');

  await page.goto('/tests/editor?file=services/users/crud.test.yaml');
  const file = page.getByRole('textbox', { name: 'services/users/crud.test.yaml' });
  await expect.poll(() => textOf(file)).toMatch(/id: createsGrace[\s\S]*email: grace@example\.com/);
});

solo('imports a HAR file with a flow test after a preview', async ({ page }) => {
  await page.goto('/client');
  await page.getByRole('button', { name: 'New request, collection or import' }).click();
  await page.getByRole('menuitem', { name: /Import HAR/ }).click();
  const dialog = page.getByRole('dialog', { name: 'Import a HAR file' });
  await dialog.getByLabel('HAR file').setInputFiles(har);
  await dialog.getByRole('textbox', { name: 'Flow test' }).fill('users.recorded#replaysSession');
  await dialog.getByRole('button', { name: 'Preview' }).click();

  const changes = dialog.getByRole('list', { name: 'Changes' });
  await expect(changes.getByText('services/users/recorded.test.yaml')).toBeVisible();
  await expect(dialog.getByText(/filtered 1 static/)).toBeVisible();
  await dialog.getByRole('button', { name: 'Write files' }).click();
  await expect(dialog).toBeHidden();

  // The sidebar lists the new flow; opening it shows the flow tests by ID.
  await openFlow(page);
  await expect(
    page.getByRole('list', { name: 'Flow tests' }).getByText('users.recorded#replaysSession'),
  ).toBeVisible();
});

test('reaches every part of the request from the keyboard', async ({ page }) => {
  await openApi(page, 'List users');
  const tabs = page.getByRole('tablist', { name: 'Request' });
  await tabs.getByRole('tab', { name: /^Params\b/, selected: true }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(tabs.getByRole('tab', { selected: true })).toHaveAccessibleName(/^Headers\b/);
  await expect(page.getByRole('button', { name: 'Send', exact: true })).toBeEnabled();
});

solo('moves a recorded flow stage up and saves the steps in their new order', async ({ page }) => {
  await page.goto('/client');
  await page.getByRole('button', { name: 'New request, collection or import' }).click();
  await page.getByRole('menuitem', { name: /Import HAR/ }).click();
  const dialog = page.getByRole('dialog', { name: 'Import a HAR file' });
  await dialog.getByLabel('HAR file').setInputFiles(har);
  await dialog.getByRole('textbox', { name: 'Flow test' }).fill('users.reordered#replaysSession');
  await dialog.getByRole('button', { name: 'Preview' }).click();
  await dialog.getByRole('button', { name: 'Write files' }).click();
  await expect(dialog).toBeHidden();

  await openFlow(page);
  await page.getByRole('button', { name: 'Edit users.reordered#replaysSession' }).click();
  const stages = page.getByRole('table', { name: 'Stages' });
  const first = await stages.getByRole('combobox', { name: 'Stage 1 api' }).inputValue();
  const second = await stages.getByRole('combobox', { name: 'Stage 2 api' }).inputValue();
  // Stage 1 lists users and stage 2 creates one, so swapping them keeps stage 3's saved userId.
  await stages.getByRole('button', { name: 'Move up stage 2' }).click();
  await expect(page.getByText('Stage 2 moved up to place 1.')).toBeAttached();
  await expect(stages.getByRole('button', { name: 'Move down stage 1' })).toBeFocused();

  await page.getByRole('button', { name: 'Save changes to flow' }).click();
  const save = page.getByRole('dialog', { name: 'Save changes to users.reordered#replaysSession' });
  await expect(save.getByLabel('Changes to services/users/reordered.test.yaml')).toBeVisible();
  await save.getByRole('button', { name: 'Save' }).click();
  await expect(save).toBeHidden();

  await page.goto('/tests/editor?file=services/users/reordered.test.yaml');
  const file = page.getByRole('textbox', { name: 'services/users/reordered.test.yaml' });
  await expect
    .poll(() => textOf(file))
    .toMatch(new RegExp(`call: ${second}[\\s\\S]*call: ${first}`));
});
