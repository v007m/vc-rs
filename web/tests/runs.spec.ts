import { expect, test } from '@playwright/test';
import { requiresVcUi, runAllTests } from './support';

requiresVcUi();

test('runs every test of the seed project and shows the outcome', async ({ page }) => {
  await runAllTests(page);
  await expect(page.getByRole('img', { name: /of 3 tests/ })).toBeVisible();
  // The log names a test by its label: the full ID, plus the row and repeat it ran as.
  await expect(page.getByRole('log', { name: 'Run events, newest first' })).toContainText(
    'users.crud#listsUsers passed',
  );
});

test('filters the event log by level', async ({ page }) => {
  await runAllTests(page);
  await page.getByRole('group', { name: 'Level' }).getByRole('button', { name: 'Errors' }).click();
  await expect(page.getByRole('button', { name: 'Errors' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(page.getByRole('log')).not.toContainText('started:');
});

test('lists the finished run in recent runs and opens it from the history', async ({ page }) => {
  await runAllTests(page);
  // Other workers share this vc ui: the newest run may still be going, or be a run of one test.
  // Open a finished run of every test.
  // The outcome is a visually hidden span, so Chromium puts a space before its comma.
  const recent = page.getByRole('list', { name: 'Recent runs' });
  await recent
    .getByRole('link', { name: /^#\d+ all tests ?, (Passed|Failed)/ })
    .first()
    .click();
  // The top row and the run's card both name the run; the card's heading is in the main view.
  await expect(page.getByRole('main').getByRole('heading', { name: /^Run #\d+$/ })).toBeVisible();
  await expect(page.getByRole('listbox', { name: /^Tests in run #\d+$/ })).toContainText(
    'users.crud#listsUsers',
  );
  await recent.getByRole('link', { name: /Last live run/ }).click();
  await expect(page.getByRole('log', { name: 'Run events, newest first' })).toBeVisible();
});

test('opens the ended run from the history, in the app', async ({ page }) => {
  await runAllTests(page);
  const heading = page.getByRole('main').getByRole('heading', { name: /^Run #\d+$/ });
  const title = (await heading.textContent()) ?? '';
  // The seed project writes no HTML report, so no path is named.
  await expect(page.getByText('HTML report')).toHaveCount(0);
  await page.getByRole('button', { name: 'Open report' }).click();
  await expect(page).toHaveURL(/\/runs\/\d+$/);
  await expect(page.getByRole('link', { name: '‹ All runs' })).toBeVisible();
  await expect(
    page.getByRole('main').getByRole('heading', { name: title, exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole('listbox', { name: `Tests in ${title.toLowerCase()}` }),
  ).toContainText('users.crud#listsUsers');
});
