// The browser pictures: the HTML report `vc report` writes and the web UI `vc ui` serves, each in
// the light and the dark theme, which both pick from `prefers-color-scheme`.
import { spawn } from 'node:child_process';
import { appendFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { agentCalls } from './agents.mjs';
import { DEMO_PORT, NOW, edit, stopChild, storedRuns, vc, vcEnv } from './project.mjs';

const THEMES = ['light', 'dark'];
const VIEWPORT = { width: 1280, height: 800 };
/** The web UI's pictures: wide enough for the sidebar, a list and a detail pane side by side. */
const WEB = { width: 1440, height: 900 };
/**
 * The report's failure picture: tall enough that the test list (`100dvh - 260px`) holds all its rows
 * unscrolled, and wide enough that the detail pane keeps the error excerpt's underline on one line.
 */
const REPORT_FAILURE = { width: 1520, height: 1060 };

async function newPage(browser) {
  const context = await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 2, locale: 'en-US', timezoneId: 'UTC', reducedMotion: 'reduce' });
  const page = await context.newPage();
  await page.clock.setFixedTime(NOW);
  return page;
}

/** Takes the page in each theme; `prepare` brings it to the state to show. */
async function bothThemes(page, save, area, name, prepare = async () => {}, clip = undefined) {
  for (const colorScheme of THEMES) {
    await page.emulateMedia({ colorScheme });
    await prepare();
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(300);
    await save(await page.screenshot({ animations: 'disabled', caret: 'hide', clip }), area, `${name}-${colorScheme}`);
  }
}

/** The single-file report of the last test run: its summary, then a failing test opened. */
export async function captureReport({ browser, save }, { vcBin, project, root, at }) {
  const out = join(root, 'report');
  // Runs 1 to 3 are test runs; anything else means a step went missing.
  const runs = storedRuns(project).map(({ id, kind }) => `${id}:${kind}`).join(' ');
  if (runs !== '1:run 2:run 3:run') throw new Error(`expected runs 1:run 2:run 3:run, found ${runs}`);
  vc(vcBin, project, ['report', '3', '--single-file', '--out', out], at);
  const page = await newPage(browser);
  try {
    await page.goto(pathToFileURL(join(out, 'report.html')).href);
    await page.getByText('passed').first().waitFor();
    await bothThemes(page, save, 'report', 'summary');
    await page.setViewportSize(REPORT_FAILURE);
    await page.getByText('users.profile#getsAdaByName').first().click();
    await page.getByText('Ada Lovelace').first().waitFor();
    await page.mouse.move(0, 0);
    await page.evaluate(() => {
      for (const element of document.querySelectorAll('*')) if (element.scrollTop) element.scrollTop = 0;
      window.scrollTo(0, document.scrollingElement.scrollHeight);
    });
    // Only the test list and the opened test: the summary above is the other picture.
    const filter = await page.getByPlaceholder(/^Filter/).boundingBox();
    const top = Math.max(0, Math.round(filter.y) - 22);
    const clip = { x: 0, y: top, width: REPORT_FAILURE.width, height: REPORT_FAILURE.height - top };
    await bothThemes(page, save, 'report', 'failure', undefined, clip);
  } finally {
    await page.context().close();
  }
}

/** Starts `vc ui` in `cwd` and resolves to its one-time sign-in link and a stop function. */
function startUi(vcBin, cwd) {
  // --project keeps a folder with no config from opening the Scratch Pad in the real user data (D1681).
  const child = spawn(vcBin, ['ui', '--no-open', '--port', '0', '--project', cwd], { cwd, env: vcEnv(NOW), stdio: ['ignore', 'pipe', 'inherit'] });
  const exited = new Promise((resolve) => child.on('exit', resolve));
  const stop = () => stopChild(child, exited, () => child.kill('SIGTERM'));
  return new Promise((resolve, reject) => {
    let output = '';
    child.stdout.on('data', (chunk) => {
      output += chunk;
      const link = /vc ui: (http:\/\/\S+\?token=[A-Za-z0-9_-]+)/.exec(output);
      if (link) resolve({ link: link[1], stop });
    });
    child.on('exit', () => reject(new Error(`vc ui exited before it served:\n${output}`)));
  });
}

/**
 * Runs `step(page, origin, shoot)` signed in to a `vc ui` started in `cwd`, then stops both;
 * `shoot(name)` takes the web picture `name` in both themes, once the status line names the git
 * branch, which comes in after the page (a `cwd` with no repository, `branch: false`, has none).
 */
async function withUi({ browser, save }, vcBin, cwd, step, { branch = true } = {}) {
  const ui = await startUi(vcBin, cwd);
  const page = await newPage(browser);
  try {
    await page.setViewportSize(WEB);
    await page.goto(ui.link);
    await page.getByRole('button', { name: 'Search or run' }).first().waitFor();
    const shoot = async (name) => {
      if (branch) await page.locator('footer[aria-label="Status"]').getByText(/^branch /).waitFor();
      await bothThemes(page, save, 'web', name);
    };
    await step(page, new URL(ui.link).origin, shoot);
  } finally {
    await page.context().close();
    await ui.stop();
  }
}

/** Waits for `locator`, then moves the mouse off anything it would light up. */
async function settle(page, locator) {
  await locator.first().waitFor();
  await page.mouse.move(0, 0);
}

/** Opens `path` and settles once `text` (a string or a locator) shows. */
async function open(page, origin, path, text) {
  await page.goto(`${origin}${path}`);
  await settle(page, typeof text === 'string' ? page.getByText(text) : text);
}

/**
 * Folds the Client's History: it lists each call with the wall-clock time it was sent, which no
 * fixed clock in the browser can hold still.
 */
async function foldHistory(page) {
  const history = page.getByRole('button', { name: 'History', exact: true });
  if ((await history.getAttribute('aria-expanded')) === 'true') await history.click();
}

/** Sends the request in the Client's open tab and waits for the demo's user list. */
async function send(page) {
  await page.getByRole('button', { name: /^Send/ }).first().click();
  await settle(page, page.getByText('Grace Hopper'));
}

/**
 * The project's screens. Every send in the Client is kept as an ad hoc run, so the run screens
 * are taken first, while the history holds only the three fixed runs.
 */
async function projectScreens(page, origin, shoot) {
  await open(page, origin, '/tests', 'getsAdaByName');
  await page.getByText('getsAdaByName').first().click();
  await settle(page, page.getByRole('link', { name: 'Open in editor' }));
  // Opening the test scrolls the tree to it; its details are at the top, beside the filters.
  await page.evaluate(() => {
    for (const element of document.querySelectorAll('*')) if (element.scrollTop) element.scrollTop = 0;
  });
  await shoot('tests');
  await open(page, origin, '/tests/editor?file=services/users/profile.test.yaml', 'No problems in this file.');
  await shoot('editor');
  await open(page, origin, '/runs/3', 'Run #3');
  await page.getByText('users.profile#getsAdaByName').first().click();
  await settle(page, page.getByText('Ada Lovelace'));
  await shoot('run');
  // Each screen is drawn before its data comes, so wait for the data, not the heading.
  await open(page, origin, '/runs', page.getByRole('button', { name: 'Run #3 actions' }));
  await shoot('runs');
  await open(page, origin, '/runs/overview', page.locator('.kpis dd', { hasText: '%' }));
  await shoot('overview');
  await page.getByRole('button', { name: 'Search or run' }).first().click();
  await page.getByRole('combobox', { name: 'Search or run' }).waitFor();
  await shoot('palette');
  await page.keyboard.press('Escape');
  await open(page, origin, '/agents', 'Connect an agent');
  await shoot('agents');
  await open(page, origin, '/settings', page.locator('.vc-table tbody th[scope="row"]'));
  await shoot('settings');
  await open(page, origin, '/settings/help', 'Around every screen');
  await shoot('help');
  await open(page, origin, '/client', 'List users');
  await foldHistory(page);
  await page.getByRole('treeitem', { name: 'List users' }).click();
  await send(page);
  await shoot('client');
  await page.getByRole('button', { name: /^Env/ }).click();
  await settle(page, page.getByRole('dialog', { name: 'Environment' }).getByText('Active variables'));
  await shoot('client-env');
  await page.keyboard.press('Escape');
}

/**
 * Schedules for the Schedules picture, added only for the last session on the project. The one that
 * runs every hour is off. The two that are on start at 02:00 on weekdays and 06:00 on Mondays (UTC);
 * should one start during that session, it adds a run that none of its pictures shows.
 */
const SCHEDULES = `
schedules:
  - id: nightlySmoke
    name: Nightly smoke
    cron: "0 2 * * 1-5"
    selectors: users.crud
    profiles: staging
  - id: hourlyProfile
    name: Profile every hour
    cron: "30 * * * *"
    selectors: users.profile
    enabled: false
  - id: weeklyOnCi
    name: Weekly on CI
    cron: "0 6 * * 1"
    runner: githubActions
`;

/**
 * A load run started here and its report. The load engine runs on real time (`tokio::time`), which
 * capture mode does not hold still, so these two pictures differ a little from one take to the next.
 */
async function loadScreens(page, origin, shoot) {
  await open(page, origin, '/runs/load', page.getByRole('button', { name: 'Start' }));
  await page.getByRole('button', { name: 'Start' }).click();
  await settle(page, page.getByRole('button', { name: 'Stop', exact: true }));
  // Halfway through the 20 s run, on the way up to its peak of 20 users at 15 s.
  await page.waitForTimeout(11_000);
  await shoot('load');
  await page.getByRole('button', { name: 'Run again' }).waitFor({ timeout: 30_000 });
  await page.getByRole('group', { name: 'Show' }).getByRole('button', { name: 'Report' }).click();
  await page.mouse.move(0, 0);
  await shoot('load-report');
}

/**
 * A test run started here, in a session of its own, once the failing profile test is fixed, and its
 * compare with stored run #3.
 */
async function liveScreens(page, origin, shoot, { project }) {
  edit(join(project, 'services/users/profile.test.yaml'), /name: Ada Byron/, 'name: Ada Lovelace');
  await open(page, origin, '/runs', page.getByRole('button', { name: /^Run…/ }));
  // The run's end toasts for 3.2 s of real time (TOAST_MS in toasts.svelte.ts, 6 s for an error):
  // hold toasts until the next page load, so the dark picture shows it as the light one does,
  // however long the light one takes.
  await page.evaluate(() => {
    const later = window.setTimeout;
    window.setTimeout = (run, ms, ...rest) => (ms === 3200 || ms === 6000 ? 0 : later(run, ms, ...rest));
  });
  await page.getByRole('button', { name: /^Run…/ }).click();
  await page.getByRole('dialog', { name: 'Run tests' }).getByRole('button', { name: 'Run', exact: true }).click();
  await settle(page, page.getByRole('button', { name: 'Open report' }));
  await settle(page, page.getByText('The run failed'));
  await shoot('live');
  const run = /#(\d+)/.exec(await page.getByRole('heading', { name: /^Run #/ }).textContent())[1];
  await open(page, origin, `/runs/compare/3/${run}`, page.getByRole('tablist', { name: `Changes from #3 to #${run}` }));
  await page.getByRole('tab', { name: /^Fixed/ }).click();
  await page.mouse.move(0, 0);
  await shoot('compare');
}

/**
 * Schedules and agents. The server counts schedules' next runs and agents' usage on its own clock,
 * which capture mode starts at `NOW`, where the browser's clock is held too.
 */
async function agentScreens(page, origin, shoot, { vcBin, project }) {
  await open(page, origin, '/runs/schedules', 'Nightly smoke');
  await shoot('schedules');
  await agentCalls(vcBin, project, NOW);
  await open(page, origin, '/agents', page.getByRole('button', { name: 'run_tests' }));
  await shoot('agent-activity');
  await open(page, origin, '/agents/usage', page.getByRole('table', { name: 'By agent' }));
  await shoot('usage');
}

/** A folder with no project: the Client sends a request, and Save as api asks to set one up. */
async function setupScreen(page, origin, shoot) {
  await open(page, origin, '/client', 'No saved requests yet.');
  await foldHistory(page);
  await page.getByRole('button', { name: 'New request' }).last().click();
  await page.getByRole('textbox', { name: 'URL' }).fill(`http://localhost:${DEMO_PORT}/users`);
  await send(page);
  await page.getByRole('button', { name: 'More save options' }).click();
  await page.getByRole('menuitem', { name: /^Save as…/ }).click();
  await settle(page, page.getByRole('dialog', { name: 'Set up a project to save' }));
  await shoot('save-as-api');
}

/**
 * The web UI over the scratch project: tests, the editor, a stored run with its failure, all runs,
 * the overview, the command palette, agents, settings, help and the Client; then a load run; then a
 * live run and its compare; then, with schedules added, schedules and agents at work; last a folder with no
 * project, where saving a request first sets one up.
 */
export async function captureWebUi(tools, { vcBin, project, root }) {
  await withUi(tools, vcBin, project, projectScreens);
  await withUi(tools, vcBin, project, loadScreens);
  await withUi(tools, vcBin, project, (page, origin, shoot) => liveScreens(page, origin, shoot, { project }));
  appendFileSync(join(project, 'vibranium.config.yaml'), SCHEDULES);
  await withUi(tools, vcBin, project, (page, origin, shoot) => agentScreens(page, origin, shoot, { vcBin, project }));
  const empty = join(root, 'my-api');
  mkdirSync(empty);
  await withUi(tools, vcBin, empty, setupScreen, { branch: false });
}
