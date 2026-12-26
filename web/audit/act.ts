import { expect, type Page } from '@playwright/test';

/** Clicks the first button named `name` (a string matches exactly). */
export const click = (page: Page, name: RegExp | string) =>
  page
    .getByRole('button', { name, exact: typeof name === 'string' })
    .first()
    .click();

/**
 * Shows the sidebar, a drawer at 1024 px, and waits until it has opened (D1706): the toggle
 * says it is expanded and the drawer's slide has finished, so the next step never acts on, or
 * measures, a drawer still moving in. It waits for the top row first, so a page still loading
 * never reads as one whose sidebar is already in the layout.
 */
export async function sidebar(page: Page): Promise<void> {
  await page.getByRole('banner').first().waitFor({ state: 'visible' });
  const drawer = page.getByRole('button', { name: /show sidebar/i });
  if (!(await drawer.isVisible())) return;
  await drawer.click();
  await expect(drawer).toHaveAttribute('aria-expanded', 'true');
  const aside = page.locator('#sidebar');
  await aside.waitFor({ state: 'visible' });
  await aside.evaluate((element) =>
    Promise.all(element.getAnimations({ subtree: true }).map((running) => running.finished)),
  );
}
