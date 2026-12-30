import { expect, test } from '@playwright/test';
import { requiresVcUi, runStatus } from './support';

requiresVcUi();

test('lists the seed tests as a tree of files', async ({ page }) => {
  await page.goto('/tests');
  const tree = page.getByRole('tree', { name: 'Tests' });
  await expect(page.getByText('3 tests in 1 file')).toBeVisible();
  await expect(tree.getByRole('treeitem')).toHaveCount(4);
  await expect(tree.getByRole('treeitem', { name: /users\.crud/ })).toHaveAttribute(
    'aria-expanded',
    'true',
  );
});

test('moves through the tree with the keyboard', async ({ page }) => {
  await page.goto('/tests');
  const items = page.getByRole('tree', { name: 'Tests' }).getByRole('treeitem');
  await items.first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(items.nth(1)).toBeFocused();
  await page.keyboard.press('Space');
  await expect(items.nth(1)).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('region', { name: 'Selection' })).toContainText('1 selected');
});

test('filters by text and runs one test from its detail', async ({ page }) => {
  await page.goto('/tests');
  await page.getByRole('searchbox', { name: 'Filter tests with query syntax' }).fill('creates');
  const tree = page.getByRole('tree', { name: 'Tests' });
  await expect(tree.getByRole('treeitem')).toHaveCount(2);
  await tree.getByText('Creates a user with the given email').click();
  await expect(
    page.getByRole('heading', { name: 'Creates a user with the given email' }),
  ).toBeVisible();
  await page.getByRole('button', { name: 'Run this test' }).click();
  // See it in Runs shows only while the run goes, and a run of one test can end first, so go
  // through Runs › Recent in the app: a reload would drop the page's live run.
  await page
    .getByRole('navigation', { name: 'Spaces' })
    .getByRole('link', { name: 'Runs' })
    .click();
  await page
    .getByRole('list', { name: 'Recent runs' })
    .getByRole('link', { name: /^(Live run|Last live run)/ })
    .click();
  await expect(runStatus(page)).toHaveText(/Running|Passed|Failed/, { timeout: 30_000 });
});

test('keeps a long test ID inside its column at 1280 px with the sidebar open', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 860 });
  await page.goto('/tests');
  const tree = page.getByRole('tree', { name: 'Tests' });
  await tree.getByText('Creates a user with the given email').click();
  const detail = page.getByRole('heading', { name: 'Creates a user with the given email' });
  await expect(detail).toBeVisible();
  // The seed's IDs are short; a 200-character one is what made the tree run under the detail.
  await tree
    .locator('.row.test .vc-mono')
    .first()
    .evaluate((id) => {
      id.textContent = 'reconcilesEveryLedgerEntry'.repeat(8);
    });
  const treeBox = await tree.boundingBox();
  const detailBox = await detail.boundingBox();
  expect(treeBox && detailBox && treeBox.x + treeBox.width <= detailBox.x).toBe(true);
  const filter = await page
    .getByRole('searchbox', { name: 'Filter tests with query syntax' })
    .boundingBox();
  expect(filter && detailBox && filter.x + filter.width <= detailBox.x).toBe(true);
});
