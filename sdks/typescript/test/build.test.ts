import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  realpathSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { describe, expect, it } from 'vitest';
import { type BuildOptions, type LineMap, build, findModules } from '../src/index.js';
import { main } from '../src/build/cli.js';

const FAKE = fileURLToPath(new URL('./fixtures/fake-vc.mjs', import.meta.url));
const SDK = pathToFileURL(fileURLToPath(new URL('../src/index.ts', import.meta.url))).href;

/** A scratch project holding `files`, each module importing the SDK from this checkout. */
function projectWith(files: Readonly<Record<string, string>>): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-build-')));
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text.replaceAll('@v007m/vibranium-sdk', SDK));
  }
  return root;
}

/** The 1-based line of the one line of `text` holding `marker`. */
function lineIn(text: string, marker: string): number {
  const found = text
    .split('\n')
    .flatMap((line, index) => (line.includes(marker) ? [index + 1] : []));
  if (found.length !== 1) throw new Error(`${marker} is on ${found.length} lines`);
  return found[0] as number;
}

async function built(root: string, extra: Partial<BuildOptions> = {}) {
  const lines: string[] = [];
  const env = { ...process.env, VIBRANIUM_BIN: FAKE, FAKE_VC_EXPORT: 'echo' };
  const result = await build({ root, env, print: (line) => lines.push(line), ...extra });
  return { ...result, out: lines.join('\n') };
}

const read = (root: string, path: string): string => readFileSync(join(root, path), 'utf8');

const CRUD = `import { call, fn, status, test, testFile } from '@v007m/vibranium-sdk';

export const crud = testFile('Users CRUD').tests(
  test('seedsFirst')
    .before(fn(() => ({ seeded: true }))) // SITE:inline
    .call('users#list'),
  test('listsUsers') // SITE:lists
    .call('users#list')
    .expect(status(200)), // SITE:status
);
`;

const ORDERS = `import { api, apiFile } from '@v007m/vibranium-sdk';

export const orders = apiFile('Orders').apis(api('list').get('/orders'));
`;

describe('vibranium-sdk build', () => {
  it('finds *.vc modules, skipping node_modules and dot folders', () => {
    const root = projectWith({
      'services/users/crud.vc.ts': '',
      'services/users/helper.ts': '',
      'load/peak.vc.mjs': '',
      'node_modules/x/a.vc.ts': '',
      '.vibranium/build/ts/b.vc.ts': '',
    });
    expect(findModules(root)).toEqual(['load/peak.vc.mjs', 'services/users/crud.vc.ts']);
  });

  it('writes each file and its line map, and lists the tests with an inline function', async () => {
    const root = projectWith({
      'services/users/crud.vc.ts': CRUD,
      'services/orders/orders.vc.ts': ORDERS,
    });
    const result = await built(root);
    expect(result.exit).toBe(0);
    expect(result.written).toEqual([
      '.vibranium/build/ts/services/orders/orders.api.yaml',
      '.vibranium/build/ts/services/orders/orders.api.yaml.map.json',
      '.vibranium/build/ts/services/users/crud.test.yaml',
      '.vibranium/build/ts/services/users/crud.test.yaml.map.json',
    ]);
    const yaml = read(root, '.vibranium/build/ts/services/users/crud.test.yaml');
    expect(yaml).not.toContain('seedsFirst');
    expect(yaml).toContain('id: listsUsers');
    const map = JSON.parse(
      read(root, '.vibranium/build/ts/services/users/crud.test.yaml.map.json'),
    ) as LineMap;
    expect(map).toMatchObject({ version: 1, source: 'services/users/crud.vc.ts' });
    const at = (yamlLine: number) => map.lines.filter(([line]) => line <= yamlLine).at(-1)?.[1];
    expect(at(lineIn(yaml, 'id: listsUsers'))).toBe(lineIn(CRUD, '// SITE:lists'));
    expect(at(lineIn(yaml, 'status: 200'))).toBe(lineIn(CRUD, '// SITE:status'));
    expect(map.lines.map(([line]) => line)).toEqual(
      [...map.lines.map(([line]) => line)].sort((a, b) => a - b),
    );
    expect(result.runnerOnly).toMatchObject([
      { test: 'users.crud#seedsFirst', callbacks: [{ id: 'cb1' }] },
    ]);
    expect(result.out).toContain(
      `skipped users.crud#seedsFirst: it runs only in the test runner (inline function at services/users/crud.vc.ts:${lineIn(CRUD, '// SITE:inline')}:`,
    );
    expect(result.out).toContain('built 2 files into .vibranium/build/ts/');
  });

  it('exits 1 under --portable when a test runs only in the test runner, and lists the whole files', async () => {
    const root = projectWith({
      'services/orders/orders.vc.ts': `import { api, apiFile } from '@v007m/vibranium-sdk';
export const orders = apiFile('Orders').beforeRequest(({ request }) => request).apis(api('list').get('/orders'));
`,
    });
    const result = await built(root, { portable: true });
    expect(result.exit).toBe(1);
    expect(result.written).toEqual([]);
    expect(result.out).toContain(
      'skipped .vibranium/build/ts/services/orders/orders.api.yaml (the whole file)',
    );
    expect(result.out).toContain(
      'error: --portable: 1 left out, as only the test runner runs them',
    );
  });

  it('clears only its own build folder before writing', async () => {
    const root = projectWith({
      'services/orders/orders.vc.ts': ORDERS,
      '.vibranium/build/ts/services/gone/gone.test.yaml': 'name: Gone\n',
      '.vibranium/build/py/services/kept/kept.test.yaml': 'name: Kept\n',
      '.vibranium/runs/index.json': '{}',
    });
    expect((await built(root)).exit).toBe(0);
    expect(existsSync(join(root, '.vibranium/build/ts/services/gone'))).toBe(false);
    expect(read(root, '.vibranium/build/py/services/kept/kept.test.yaml')).toBe('name: Kept\n');
    expect(read(root, '.vibranium/runs/index.json')).toBe('{}');
  });

  it('refuses to clear a build folder that leads outside the project, and exits 2', async () => {
    const outside = realpathSync(mkdtempSync(join(tmpdir(), 'vc-outside-')));
    mkdirSync(join(outside, 'ts'));
    writeFileSync(join(outside, 'ts/keep.txt'), 'mine');
    const links = [
      ['.vibranium/build/ts', join(outside, 'ts')],
      ['.vibranium/build', outside],
    ] as const;
    for (const [link, target] of links) {
      const root = projectWith({ 'services/orders/orders.vc.ts': ORDERS });
      mkdirSync(dirname(join(root, link)), { recursive: true });
      symlinkSync(target, join(root, link), 'dir');
      const result = await built(root);
      expect(result.exit).toBe(2);
      expect(result.out).toContain('leads outside the project; remove it by hand');
      expect(read(outside, 'ts/keep.txt')).toBe('mine');
    }
  });

  it('refuses to write through a .vibranium or build folder that leads outside the project', async () => {
    for (const link of ['.vibranium', '.vibranium/build']) {
      const outside = realpathSync(mkdtempSync(join(tmpdir(), 'vc-outside-')));
      const root = projectWith({ 'services/orders/orders.vc.ts': ORDERS });
      mkdirSync(dirname(join(root, link)), { recursive: true });
      symlinkSync(outside, join(root, link), 'dir');
      const result = await built(root);
      expect(result.exit).toBe(2);
      expect(result.out).toContain(`${link} leads outside the project; remove it by hand`);
      expect(result.written).toEqual([]);
      expect(readdirSync(outside)).toEqual([]);
    }
  });

  it('warns about random and time-based values the load freezes, and puts the globals back', async () => {
    const code = `import { randomUUID } from 'node:crypto';
import { test, testFile, v } from '@v007m/vibranium-sdk';

const stamp = Date.now(); // SITE:now
const pick = Math.random(); // SITE:random
const key = randomUUID(); // SITE:uuid
const day = new Date().toISOString(); // SITE:date
const fixed = new Date(0).toISOString();

export const frozen = testFile('Frozen').vars({ stamp, pick, key, day, fixed }).tests(test('usesThem').call('users#list'));
`;
    const now = Date.now;
    const DateBefore = Date;
    const root = projectWith({ 'services/users/frozen.vc.ts': code });
    const result = await built(root);
    expect(result.exit).toBe(0);
    expect(result.frozen.map(({ call, site }) => [call, site.line])).toEqual([
      ['Date.now()', lineIn(code, '// SITE:now')],
      ['Math.random()', lineIn(code, '// SITE:random')],
      ['randomUUID()', lineIn(code, '// SITE:uuid')],
      ['new Date()', lineIn(code, '// SITE:date')],
    ]);
    expect(result.out).toContain(
      `warning: services/users/frozen.vc.ts:${lineIn(code, '// SITE:now')}:20 calls Date.now() while the tests load`,
    );
    expect(result.out).toContain('use fake.* for a value per run, or ${now} for the time');
    expect(Date.now).toBe(now);
    expect(Date).toBe(DateBefore);
    expect(new Date(0) instanceof DateBefore).toBe(true);
  });

  it('exits 2 and writes nothing when a code test does not compile', async () => {
    const code = `import { test, testFile } from '@v007m/vibranium-sdk';
export const broken = testFile('Broken').tests(
  test('callsNothing').call('BROKEN'), // SITE:broken
);
`;
    const root = projectWith({ 'services/users/broken.vc.ts': code });
    const result = await built(root);
    expect(result.exit).toBe(2);
    expect(result.written).toEqual([]);
    expect(result.out).toContain(
      `--> services/users/broken.vc.ts:${lineIn(code, '// SITE:broken')}:`,
    );
    expect(result.out).toContain('error: the code tests do not compile');
    expect(existsSync(join(root, '.vibranium/build/ts'))).toBe(false);
  });

  it('exits 2 when a module fails to load, or two files of a module share a path', async () => {
    const throws = projectWith({ 'services/a/a.vc.ts': "throw new Error('no fixtures');\n" });
    const failed = await built(throws);
    expect(failed.exit).toBe(2);
    expect(failed.out).toContain('error: could not load the code tests: Error: no fixtures');

    const twice = projectWith({
      'services/a/a.vc.ts': `import { test, testFile } from '@v007m/vibranium-sdk';
export const one = testFile('One').tests(test('a').call('x#y'));
export const two = testFile('Two').tests(test('b').call('x#y'));
`,
    });
    const clash = await built(twice);
    expect(clash.exit).toBe(2);
    expect(clash.out).toContain('two test files map to .vibranium/build/ts/services/a/a.test.yaml');
  });

  it('builds nothing, and starts no vc, when no module exports a file', async () => {
    const root = projectWith({ 'services/a/a.vc.ts': 'export const answer = 42;\n' });
    const lines: string[] = [];
    const result = await build({ root, env: { PATH: '' }, print: (line) => lines.push(line) });
    expect(result).toMatchObject({ exit: 0, written: [] });
    expect(lines.join('\n')).toMatch(/^no code tests: no module under .* exports a file builder$/);
  });

  it('takes `build [--portable]`, `collect <file>` or `diagnose`, and nothing else', async () => {
    const root = projectWith({ 'services/a/a.vc.ts': 'export {};\n' });
    const lines: string[] = [];
    const print = (line: string) => lines.push(line);
    expect(await main(['build', '--watch'], { root, print })).toBe(2);
    expect(await main([], { root, print })).toBe(2);
    expect(await main(['--help'], { root, print })).toBe(0);
    expect(await main(['build', '--portable'], { root, print })).toBe(0);
    expect(lines.slice(0, 4)).toEqual([
      'error: unknown flag --watch',
      'usage: vibranium-sdk build [--portable] | collect <file> | diagnose',
      'error: no command',
      'usage: vibranium-sdk build [--portable] | collect <file> | diagnose',
    ]);
  });
});
