import { spawnSync } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { vibranium } from '../src/index.js';

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const SDK = here('../../typescript');
const FAKE = here('../../typescript/test/fixtures/fake-vc.mjs');
const PLUGIN = here('../dist/index.js');
const JEST = join(realpathSync(here('../node_modules/jest')), 'bin/jest.js');

const CRUD = `import { status, test, testFile } from '@v007m/vibranium-sdk';

export const crud = testFile('Users CRUD').tests(
  test('getsUser').call('users#get'),
  test('failsLogin') // SITE:fails
    .call('users#login')
    .expect(status(200)),
  test('skipsLater').call('users#get'),
  test('readsRows').call('users#get').examples([{ n: 1 }, { n: 2 }]),
);
`;

const LIST = `tests:
  - id: listsOrders
    call: orders#list
  - id: failsPaging
    call: orders#list
`;

const PLAIN = `test('adds', () => expect(1 + 1).toBe(2));
`;

/** A scratch project using the preset's build, with the SDK linked in. */
function projectWith(files: Readonly<Record<string, string>>, config = '{}'): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-jest-')));
  const all = {
    ...files,
    'jest.config.mjs': `import { vibranium } from ${JSON.stringify(PLUGIN)};\nexport default { ...vibranium(${config}), cacheDirectory: '.jest-cache' };\n`,
  };
  for (const [path, text] of Object.entries(all)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  mkdirSync(join(root, 'node_modules/@v007m'), { recursive: true });
  symlinkSync(SDK, join(root, 'node_modules/@v007m/vibranium-sdk'));
  return root;
}

interface Assertion {
  readonly fullName: string;
  readonly status: string;
  readonly failureMessages: readonly string[];
}

interface Report {
  readonly testResults: readonly {
    readonly name: string;
    readonly message: string;
    readonly assertionResults: readonly Assertion[];
  }[];
}

let calls = 0;

/** Runs `jest` in `root` with the fake vc; gives its JSON report and the fake's run log. */
function jest(root: string, args: readonly string[] = [], extra: NodeJS.ProcessEnv = {}) {
  calls += 1;
  const out = join(root, `report-${calls}.json`);
  const log = join(root, `fake-${calls}.log`);
  const child = spawnSync(
    process.execPath,
    [JEST, '--ci', '--json', `--outputFile=${out}`, ...args],
    {
      cwd: root,
      encoding: 'utf8',
      env: {
        ...process.env,
        NODE_OPTIONS: '--experimental-vm-modules --no-warnings',
        VIBRANIUM_BIN: FAKE,
        FAKE_VC_TESTS: '1',
        FAKE_VC_LOG_FILE: log,
        ...extra,
      },
    },
  );
  if (!existsSync(out)) throw new Error(`jest wrote no report:\n${child.stdout}${child.stderr}`);
  const report = JSON.parse(readFileSync(out, 'utf8')) as Report;
  const runs = existsSync(log)
    ? readFileSync(log, 'utf8')
        .split('\n')
        .filter(Boolean)
        .map((line) => JSON.parse(line) as { ids?: string[] })
        .flatMap((entry) => (entry.ids ? [entry.ids] : []))
    : [];
  return { report, runs, exit: child.status, output: `${child.stdout}${child.stderr}` };
}

const statuses = (report: Report): Record<string, string> =>
  Object.fromEntries(
    report.testResults.flatMap((file) =>
      file.assertionResults.map((test) => [test.fullName, test.status]),
    ),
  );

const PROJECT = {
  'services/users/crud.vc.ts': CRUD,
  'services/orders/list.test.yaml': LIST,
  'test/plain.test.ts': PLAIN,
};

describe('the Jest preset', () => {
  it('runs each code module and YAML test file as a test file, passing a skipped test, and keeps the default tests', () => {
    const root = projectWith(PROJECT);
    const { report, runs, exit } = jest(root);
    expect(exit).toBe(1);
    expect(statuses(report)).toEqual({
      'users.crud getsUser': 'passed',
      'users.crud failsLogin': 'failed',
      'users.crud skipsLater': 'passed',
      'users.crud readsRows [row 1]': 'passed',
      'users.crud readsRows [row 2]': 'passed',
      'orders.list listsOrders': 'passed',
      'orders.list failsPaging': 'failed',
      adds: 'passed',
    });
    expect(runs.sort()).toEqual([['orders.list'], ['users.crud']]);
  });

  it('fails a test with the check, the code site and the redacted exchange', () => {
    const root = projectWith(PROJECT);
    const { report } = jest(root, ['services/users']);
    const failed = report.testResults
      .flatMap((file) => file.assertionResults)
      .find((test) => test.fullName === 'users.crud failsLogin');
    const message = failed?.failureMessages.join('\n') ?? '';
    expect(message).toContain('users.crud#failsLogin: status 500 is not 200 [V5101]');
    const line = CRUD.split('\n').findIndex((text) => text.includes('SITE:fails')) + 1;
    expect(message).toContain(`--> services/users/crud.vc.ts:${line}:`);
    expect(message).toContain('GET http://localhost:9/users/1 → 500');
  });

  it('runs only what -t picks, as one run of those instances', () => {
    const root = projectWith(PROJECT);
    const { report, runs } = jest(root, ['-t', 'row 2']);
    expect(statuses(report)['users.crud readsRows [row 2]']).toBe('passed');
    expect(statuses(report)['users.crud getsUser']).toBe('pending');
    expect(runs).toEqual([['users.crud#readsRows:2']]);
  });

  it('splits the files across shards', () => {
    const root = projectWith(PROJECT);
    const first = jest(root, ['--shard=1/2']).runs;
    const second = jest(root, ['--shard=2/2']).runs;
    expect([...first, ...second].flat().sort()).toEqual(['orders.list', 'users.crud']);
  });

  it('fails the file with the compile errors when its tests do not compile', () => {
    const root = projectWith({
      'services/users/broken.vc.ts': `import { test, testFile } from '@v007m/vibranium-sdk';
export const broken = testFile('Broken').tests(test('callsNothing').call('BROKEN'));
`,
    });
    const { report, exit } = jest(root);
    expect(exit).toBe(1);
    expect(report.testResults[0]?.message).toContain('error: the tests do not compile');
    expect(report.testResults[0]?.message).toContain('--> services/users/broken.vc.ts:2:');
  });

  it('matches its files next to the Jest defaults, and transforms them through its transformer', () => {
    const preset = vibranium({ profile: 'ci' });
    expect(preset.testMatch.slice(-2)).toEqual(['**/*.vc.{ts,mts,js,mjs}', '**/*.test.yaml']);
    expect(preset.testMatch).toHaveLength(4);
    expect(
      Object.values(preset.transform).map(([path, options]) => [
        path.endsWith('transform.js'),
        options,
      ]),
    ).toEqual([
      [true, { profile: 'ci' }],
      [true, { profile: 'ci' }],
      [true, { profile: 'ci' }],
    ]);
    expect(preset.extensionsToTreatAsEsm).not.toContain('.mjs');
  });
});
