import { expect, test, type Locator, type Page } from '@playwright/test';

/** Skips the calling spec file until `vc ui` serves the web UI (C5); VC_E2E=1 turns it on. */
export function requiresVcUi(): void {
  test.skip(process.env.VC_E2E !== '1', 'needs `vc ui` (C5); set VC_E2E=1');
}

/** A value the global setup passed on, such as VC_E2E_AGENT_TOKEN; missing is a setup bug. */
export function fromSetup(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`the global setup set no ${name}`);
  return value;
}

/**
 * The live run's outcome badge. Other live regions share the page (the sidebar's git status, the
 * top bar's progress, a Tests page note), so it is the status in the main view that holds one of
 * the run's phases.
 */
export function runStatus(page: Page): Locator {
  return page
    .getByRole('main')
    .getByRole('status')
    .filter({ hasText: /^(Not started|Running|Passed|Failed|Cancelled|Stopped by an error)$/ });
}

/**
 * Runs every test of the seed project from Runs, as a user does: the live run's **Run…** opens
 * the Run dialog, and its **Run** starts the run with no selector. Waits for the run to end.
 */
export async function runAllTests(page: Page): Promise<void> {
  await page.goto('/runs/live');
  await page.getByRole('main').getByRole('button', { name: 'Run…', exact: true }).click();
  await page
    .getByRole('dialog', { name: 'Run tests' })
    .getByRole('button', { name: 'Run', exact: true })
    .click();
  await expect(runStatus(page)).toHaveText(/Passed|Failed/, { timeout: 30_000 });
}

/**
 * The text of a file open in the editor's YAML view (CodeMirror, D474), one line per `.cm-line`.
 * The view is a content-editable textbox with no value to read; the seed's files are short
 * enough that every line is drawn.
 */
export async function textOf(view: Locator): Promise<string> {
  return (await view.locator('.cm-line').allTextContents()).join('\n');
}
