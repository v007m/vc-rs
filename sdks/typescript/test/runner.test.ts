import { mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { describe, expect, it } from 'vitest';
import { project } from '../src/index.js';
import {
  type Collected,
  type CollectedFile,
  type Framework,
  TestFailure,
  collect,
  defineSuite,
  failureText,
  selectors,
  suiteStub,
} from '../src/runner/index.js';
import { main } from '../src/build/cli.js';

const FAKE = fileURLToPath(new URL('./fixtures/fake-vc.mjs', import.meta.url));
const SDK = pathToFileURL(fileURLToPath(new URL('../src/index.ts', import.meta.url))).href;

function projectWith(files: Readonly<Record<string, string>>): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-runner-')));
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text.replaceAll('@v007m/vibranium-sdk', SDK));
  }
  return root;
}

function lineIn(text: string, marker: string): number {
  return text.split('\n').findIndex((line) => line.includes(marker)) + 1;
}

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

const API = `import { api, apiFile } from '@v007m/vibranium-sdk';
export const users = apiFile('Users').apis(api('get').get('/users/1'));
`;

const env = (log?: string): NodeJS.ProcessEnv => ({
  ...process.env,
  VIBRANIUM_BIN: FAKE,
  FAKE_VC_TESTS: '1',
  ...(log ? { FAKE_VC_LOG_FILE: log } : {}),
});

const scratch = () =>
  projectWith({
    'services/users/crud.vc.ts': CRUD,
    'services/users/users.vc.ts': API,
    'services/orders/list.test.yaml': LIST,
  });

const files = (collected: Collected): readonly CollectedFile[] => {
  if ('error' in collected) throw new Error(collected.error);
  return collected.files;
};

interface Recorded {
  readonly names: string[];
  readonly tests: Map<string, (skip: (reason: string) => void) => Promise<void>>;
  readonly starts: ((willRun: (name: string) => boolean) => Promise<void>)[];
  readonly ends: (() => Promise<void>)[];
}

/** A framework that records what the suite defines, collecting `file`. */
function recorder(file: string): Framework & Recorded {
  const names: string[] = [];
  let scope = '';
  return {
    names,
    tests: new Map(),
    starts: [],
    ends: [],
    describe(name, body) {
      names.push(`describe ${name}`);
      scope = `${name} `;
      body();
      scope = '';
    },
    test(name, body) {
      names.push(`test ${scope}${name}`);
      this.tests.set(`${scope}${name}`, body);
    },
    beforeAll(start) {
      this.starts.push(start);
    },
    afterAll(end) {
      this.ends.push(end);
    },
    currentFile: () => file,
  };
}

type Result = 'passed' | { skipped: string } | { failed: unknown };

async function outcome(body: (skip: (reason: string) => void) => Promise<void>): Promise<Result> {
  let skipped: string | undefined;
  try {
    await body((reason) => (skipped = reason));
  } catch (error) {
    return { failed: error };
  }
  return skipped === undefined ? 'passed' : { skipped };
}

function bodyOf(framework: Recorded, name: string) {
  const body = framework.tests.get(name);
  if (!body) throw new Error(`no test ${name}`);
  return body;
}

const ran = (log: string): unknown[] =>
  readFileSync(log, 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line) as { ids?: unknown })
    .filter((entry) => 'ids' in entry)
    .map((entry) => entry.ids);

describe('the test runner runtime', () => {
  it('plans a code module: one instance per example row, each with its ordinal', async () => {
    const root = scratch();
    const collected = await collect(join(root, 'services/users/crud.vc.ts'), { root, env: env() });
    expect(files(collected)).toEqual([
      {
        id: 'users.crud',
        instances: [
          { name: 'getsUser', test: 'users.crud#getsUser', ordinal: 1, repeatIndex: 0 },
          { name: 'failsLogin', test: 'users.crud#failsLogin', ordinal: 1, repeatIndex: 0 },
          { name: 'skipsLater', test: 'users.crud#skipsLater', ordinal: 1, repeatIndex: 0 },
          {
            name: 'readsRows [row 1]',
            test: 'users.crud#readsRows',
            ordinal: 1,
            exampleRow: 0,
            repeatIndex: 0,
          },
          {
            name: 'readsRows [row 2]',
            test: 'users.crud#readsRows',
            ordinal: 2,
            exampleRow: 1,
            repeatIndex: 0,
          },
        ],
      },
    ]);
  });

  it('plans a YAML test file, and finds no tests in a module that builds only apis', async () => {
    const root = scratch();
    const list = await collect(join(root, 'services/orders/list.test.yaml'), { root, env: env() });
    expect(
      files(list).map(({ id, instances }) => [id, instances.map((item) => item.name)]),
    ).toEqual([['orders.list', ['listsOrders', 'failsPaging']]]);
    const apis = await collect(join(root, 'services/users/users.vc.ts'), { root, env: env() });
    expect(apis).toEqual({ root, files: [] });
  });

  it('gives the compile errors, or the load error, instead of a plan', async () => {
    const broken = `import { test, testFile } from '@v007m/vibranium-sdk';
export const broken = testFile('Broken').tests(
  test('callsNothing').call('BROKEN'), // SITE:broken
);
`;
    const root = projectWith({ 'services/users/broken.vc.ts': broken });
    const collected = await collect(join(root, 'services/users/broken.vc.ts'), {
      root,
      env: env(),
    });
    expect(collected).toHaveProperty('error');
    const error = (collected as { error: string }).error;
    expect(error).toContain(`--> services/users/broken.vc.ts:${lineIn(broken, 'SITE:broken')}:`);
    expect(error).toContain('error: the tests do not compile');

    const throws = projectWith({ 'services/a/a.vc.ts': "throw new Error('no fixtures');\n" });
    const thrown = await collect(join(throws, 'services/a/a.vc.ts'), { root: throws, env: env() });
    expect((thrown as { error: string }).error).toContain('Error: no fixtures');
  });

  it('prints the plan on one prefixed line from `vibranium-sdk collect <file>`', async () => {
    const root = scratch();
    const lines: string[] = [];
    const exit = await main(['collect', 'services/orders/list.test.yaml'], {
      root,
      env: env(),
      print: (line) => lines.push(line),
    });
    expect(exit).toBe(0);
    expect(lines).toHaveLength(1);
    expect(lines[0]).toMatch(/^vibranium-collected \{"root":/);
    expect(JSON.parse((lines[0] as string).slice('vibranium-collected '.length))).toMatchObject({
      files: [{ id: 'orders.list' }],
    });
  });

  it('runs a whole file in one run: passes, skips with the reason, and fails with the story', async () => {
    const root = scratch();
    const log = join(root, 'fake.log');
    const file = join(root, 'services/users/crud.vc.ts');
    const collected = await collect(file, { root, env: env() });
    const framework = recorder(file);
    process.env.VIBRANIUM_BIN = FAKE;
    process.env.FAKE_VC_TESTS = '1';
    process.env.FAKE_VC_LOG_FILE = log;
    try {
      defineSuite(framework, { file, collected, load: (path) => import(path) });
      expect(framework.names).toEqual([
        'describe users.crud',
        'test users.crud getsUser',
        'test users.crud failsLogin',
        'test users.crud skipsLater',
        'test users.crud readsRows [row 1]',
        'test users.crud readsRows [row 2]',
      ]);
      for (const start of framework.starts) await start(() => true);
      const results = new Map<string, Result>();
      for (const [name, body] of framework.tests) results.set(name, await outcome(body));
      for (const end of framework.ends) await end();

      expect(results.get('users.crud getsUser')).toBe('passed');
      expect(results.get('users.crud readsRows [row 2]')).toBe('passed');
      expect(results.get('users.crud skipsLater')).toEqual({ skipped: 'not today' });
      const failed = (results.get('users.crud failsLogin') as { failed: TestFailure }).failed;
      expect(failed).toBeInstanceOf(TestFailure);
      expect(failed.name).toBe('AssertionError');
      expect(failed).toMatchObject({ expected: 200, actual: 500, showDiff: true });
      expect(failed.message).toContain(
        'users.crud#failsLogin: status 500 is not 200 [V5101] (in call users#get)',
      );
      expect(failed.message).toContain('✗ status: expected 200, got 500 [V5101]');
      expect(failed.message).toContain(
        `--> services/users/crud.vc.ts:${lineIn(CRUD, 'SITE:fails')}:`,
      );
      expect(failed.message).toContain('✗ body $.name: expected "Ann", got "Bob"');
      expect(failed.message).toContain('GET http://localhost:9/users/1 → 500');
      expect(failed.message).toContain('> authorization: ••••');
      expect(failed.message).toContain('< {"name":"Bob"}');
      expect(failed.stack).toBe(`AssertionError: ${failed.message}`);
      expect(ran(log)).toEqual([['users.crud']]);
    } finally {
      delete process.env.VIBRANIUM_BIN;
      delete process.env.FAKE_VC_TESTS;
      delete process.env.FAKE_VC_LOG_FILE;
    }
  });

  it('runs only the instances the framework will run, one it did not expect, and a retry, on their own', async () => {
    const root = scratch();
    const log = join(root, 'fake.log');
    const file = join(root, 'services/users/crud.vc.ts');
    const collected = await collect(file, { root, env: env() });
    const framework = recorder(file);
    Object.assign(process.env, { VIBRANIUM_BIN: FAKE, FAKE_VC_TESTS: '1', FAKE_VC_LOG_FILE: log });
    try {
      defineSuite(framework, { file, collected, load: (path) => import(path) });
      const chosen = new Set(['getsUser', 'readsRows [row 2]']);
      for (const start of framework.starts) await start((name) => chosen.has(name));
      expect(await outcome(bodyOf(framework, 'users.crud readsRows [row 2]'))).toBe('passed');
      expect(await outcome(bodyOf(framework, 'users.crud readsRows [row 1]'))).toBe('passed');
      expect(await outcome(bodyOf(framework, 'users.crud readsRows [row 2]'))).toBe('passed');
      for (const end of framework.ends) await end();
      expect(ran(log)).toEqual([
        ['users.crud#getsUser', 'users.crud#readsRows:2'],
        ['users.crud#readsRows:1'],
        ['users.crud#readsRows:2'],
      ]);
    } finally {
      delete process.env.VIBRANIUM_BIN;
      delete process.env.FAKE_VC_TESTS;
      delete process.env.FAKE_VC_LOG_FILE;
    }
  });

  it('defines nothing for a file it is not collecting, and throws a file that does not plan', () => {
    const framework = recorder('/elsewhere/other.vc.ts');
    const collected: Collected = { root: '/p', error: 'error: the tests do not compile' };
    defineSuite(framework, { file: '/p/a.vc.ts', collected, load: async () => ({}) });
    expect(framework.names).toEqual([]);
    const current = recorder('/p/a.vc.ts');
    expect(() =>
      defineSuite(current, { file: '/p/a.vc.ts', collected, load: async () => ({}) }),
    ).toThrow('error: the tests do not compile');
  });

  it('gives a file with no tests one skipped test, so the runner does not fail it', async () => {
    const framework = recorder('/p/a.vc.ts');
    defineSuite(framework, {
      file: '/p/a.vc.ts',
      collected: { root: '/p', files: [] },
      load: async () => ({}),
    });
    expect(framework.names).toEqual(['test has no vc tests']);
    expect(await outcome(bodyOf(framework, 'has no vc tests'))).toEqual({
      skipped: 'the file has no vc tests',
    });
  });

  it('selects the whole file, whole tests, or single instances', () => {
    const at = (test: string, ordinal: number) => ({
      name: `${test}:${ordinal}`,
      test,
      ordinal,
      repeatIndex: ordinal - 1,
    });
    const instances = [at('a#x', 1), at('a#y', 1), at('a#y', 2)];
    const file = { id: 'a', instances };
    expect(selectors(file, instances)).toEqual(['a']);
    expect(selectors(file, instances.slice(1))).toEqual(['a#y']);
    expect(selectors(file, [at('a#x', 1), at('a#y', 2)])).toEqual(['a#x', 'a#y:2']);
  });

  it('says a blocked test is blocked, and names the file itself for a YAML span', () => {
    const text = failureText(
      {
        label: 'orders.list#failsPaging',
        status: 'TEST_STATUS_BLOCKED',
        blockedBy: 'orders.list#seeds',
        checks: [
          {
            kind: 'CHECK_KIND_STATUS',
            passed: false,
            error: 'no response',
            span: { file: 'services/orders/list.test.yaml', startLine: 4, startColumn: 5 },
          },
        ],
      },
      '/p',
      () => undefined,
    );
    expect(text).toBe(
      [
        'orders.list#failsPaging: blocked by orders.list#seeds',
        '  ✗ status: no response',
        '    --> services/orders/list.test.yaml:4:5',
      ].join('\n'),
    );
  });

  it('writes a stub that defines the suite through the runtime, importing through the runner', () => {
    const stub = suiteStub(
      '/rt/runtime.js',
      '/p/a.vc.ts',
      { root: '/p', files: [] },
      { timeout: 5 },
    );
    expect(stub).toBe(
      '\nimport { suite as __vcSuite } from "/rt/runtime.js";\n' +
        '__vcSuite("/p/a.vc.ts", {"root":"/p","files":[]}, (path) => import(path), {"timeout":5});\n',
    );
  });
});

describe('Project.plan', () => {
  it('lists the instances a run would run, in order, with their labels', async () => {
    const root = scratch();
    await using p = project({ root, env: env() });
    const plan = await p.plan({ select: ['orders.list', 'users.crud#readsRows:2'] });
    expect(plan.instances.map(({ test, label }) => [test, label])).toEqual([
      ['orders.list#listsOrders', 'orders.list#listsOrders'],
      ['orders.list#failsPaging', 'orders.list#failsPaging'],
    ]);
    expect(plan.line).toBe('2 instances');
  });
});
