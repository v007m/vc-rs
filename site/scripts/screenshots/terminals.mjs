// The terminal pictures: `vc run` as it prints, and the TUI's tabs.
import { execFileSync } from 'node:child_process';
import { realpathSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import xterm from '@xterm/headless';
import { TERMINAL_THEMES, openTerminal, renderHtml, screenText, sleep, snapshot, trimBottom } from './terminal.mjs';
import { vcEnv } from './project.mjs';

/**
 * Run 1 in a pseudo-terminal, as `vc run` prints it with its clock at `at`, with the project path
 * shown as `~/shop`. Capture mode prints the files in plan order and steady durations.
 */
export async function consoleRun({ vcBin, project, at }) {
  const paths = [realpathSync(project), project];
  const rewrite = (raw) => paths.reduce((out, path) => out.replaceAll(path, '~/shop'), raw);
  const terminal = openTerminal({ argv: [vcBin, 'run', '--seed', '42'], cwd: project, env: vcEnv(at), cols: 104, rows: 60, rewrite });
  await terminal.exited;
  const text = screenText(terminal.term);
  const rows = trimBottom(snapshot(terminal.term));
  await terminal.close();
  // The terminal keeps no scrollback, so output taller than it would lose its first lines.
  if (!text.startsWith('plan ')) throw new Error(`\`vc run\` no longer fits in its terminal; raise its rows:\n${text}`);
  return rows;
}

/** Moves the cursor down until the screen's selected line (`▸`, or the highlighted row) shows `text`. */
async function select(terminal, text, { step = 'j', limit = 40 } = {}) {
  for (let i = 0; i < limit; i++) {
    const selected = terminal.text().split('\n').find((line) => line.includes('▸'));
    if (selected?.includes(text)) return;
    terminal.send(step);
    await sleep(120);
  }
  throw new Error(`could not select ${text}:\n${terminal.text()}`);
}

const shot = (terminal) => snapshot(terminal.term);

/** The repository, where cargo builds the frames example. */
const REPO = join(dirname(fileURLToPath(import.meta.url)), '../../..');

/**
 * A TUI frame the vc-tui `frames` example draws (`run` or `load`, #113): a fixed project over a
 * canned transport, seed 42, a fixed clock and steady timings, printed as ANSI at 120 by 34, so the
 * picture is the same on every take. `tests/frames.rs` holds its text.
 */
export async function tuiFrame(name) {
  const ansi = execFileSync('cargo', ['run', '-q', '-p', 'vc-tui', '--example', 'frames', '--', name], {
    cwd: REPO,
    encoding: 'utf8',
    env: { ...process.env, TZ: 'UTC' },
  });
  const term = new xterm.Terminal({ cols: 120, rows: 34, allowProposedApi: true, scrollback: 0 });
  await new Promise((resolve) => term.write(ansi, resolve));
  const rows = snapshot(term);
  term.dispose();
  return rows;
}

/**
 * Drives the TUI, a session at each time in `at`: Run (run 3), Explore (a test explained) and Import
 * (an OpenAPI spec from the demo, drafted); then a second session shows History with a compare, then
 * the help panel over it. The Run and Load pictures come from `tuiFrame`: a live load test's figures
 * change every time, so no load run is stored for History either.
 */
export async function tuiSessions({ vcBin, project, specUrl, at }) {
  const open = (when) => openTerminal({ argv: [vcBin, 'tui'], cwd: project, env: vcEnv(when), cols: 120, rows: 34 });
  const screens = {};
  let terminal = open(at[0]);
  try {
    console.log('  tui: run');
    await terminal.waitFor('no run yet');
    terminal.send('a');
    await terminal.waitFor(/(passed|failed) 19\/19/, { quietMs: 800 });

    console.log('  tui: explore');
    terminal.send('2');
    await terminal.waitFor('enter explains');
    await select(terminal, 'getsCreatedUser');
    terminal.send('\r');
    await terminal.waitFor('Explain');
    await terminal.waitFor('users#get');
    screens.explore = shot(terminal);

    console.log('  tui: import');
    terminal.send('5');
    await terminal.waitFor('choose the importer');
    terminal.send('j');
    await sleep(150);
    terminal.send('\r');
    await sleep(150);
    terminal.send(`${specUrl}\r`);
    await sleep(150);
    // The demo's spec as a new `people` service: `users` already has an api file.
    terminal.send('j\r');
    await sleep(150);
    terminal.send('people\r');
    await sleep(150);
    terminal.send('j ');
    await sleep(150);
    terminal.send('d');
    await terminal.waitFor(/\+\+\+|@@|new file/, { timeoutMs: 15_000, quietMs: 600 });
    screens.import = shot(terminal);
    terminal.send('q');
  } finally {
    await terminal.close();
  }
  screens.run = await tuiFrame('run');
  screens.load = await tuiFrame('load');

  terminal = open(at[1]);
  try {
    console.log('  tui: history');
    terminal.send('3');
    await terminal.waitFor('stored runs');
    await select(terminal, '#3 ');
    terminal.send('\r');
    await terminal.waitFor('Compare #2 → #3', { quietMs: 600 });
    screens.history = shot(terminal);

    console.log('  tui: help');
    terminal.send('?');
    await terminal.waitFor('Help', { quietMs: 400 });
    screens.help = shot(terminal);
    terminal.send('?');
    await sleep(150);
    terminal.send('q');
  } finally {
    await terminal.close();
  }
  return screens;
}

/** Draws each screen as HTML and takes its picture: `vc run` in both themes, the TUI in its own. */
export async function renderTerminals({ browser, save }, { cli, tui }) {
  const page = await browser.newPage({ deviceScaleFactor: 2, viewport: { width: 1200, height: 800 } });
  const picture = async (rows, theme, cols) => {
    await page.setContent(renderHtml(rows, TERMINAL_THEMES[theme], { cols }));
    await page.evaluate(() => document.fonts.ready);
    return page.locator('.screen').screenshot({ omitBackground: true });
  };
  try {
    if (cli) for (const theme of ['light', 'dark']) await save(await picture(cli, theme, 104), 'cli', `run-${theme}`);
    for (const [name, rows] of Object.entries(tui ?? {})) await save(await picture(rows, 'dark', 120), 'tui', `${name}-dark`);
  } finally {
    await page.close();
  }
}
