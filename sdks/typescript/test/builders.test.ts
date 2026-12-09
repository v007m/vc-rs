import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { parse } from 'yaml';
import {
  api,
  apiFile,
  body,
  call,
  command,
  custom,
  fn,
  is,
  reuse,
  status,
  test,
  testFile,
  v,
  check,
  replace,
  header,
} from '../src/index.js';
import { parseFrame } from '../src/builders/site.js';
import { abortable } from '../src/engine/abort.js';
import { emit, lineOf } from './helpers.js';

const HERE = fileURLToPath(import.meta.url);
const tree = (file: Parameters<typeof emit>[0]): unknown => file.build().tree;

describe('builders are immutable', () => {
  it('returns a new builder from each method and leaves the old one as it was', () => {
    const base = test('getsUser').call('users#get');
    const withStatus = base.expect(status(200));
    const withOther = base.expect(status(404));
    expect(base).not.toBe(withStatus);
    expect(testFile().tests(base).build().tree).toEqual({
      tests: [{ id: 'getsUser', call: 'users#get' }],
    });
    expect(testFile().tests(withStatus, withOther).build().tree).toEqual({
      tests: [
        { id: 'getsUser', call: 'users#get', expect: { status: 200 } },
        { id: 'getsUser', call: 'users#get', expect: { status: 404 } },
      ],
    });
  });

  it('shares nothing between branches of a list key', () => {
    const base = testFile().tags('a');
    const one = base.tags('b');
    const two = base.tags('c');
    expect(tree(one)).toEqual({ tags: ['a', 'b'] });
    expect(tree(two)).toEqual({ tags: ['a', 'c'] });
    expect(tree(base)).toEqual({ tags: ['a'] });
  });

  it('is lazy: nothing is built until build()', () => {
    let reads = 0;
    const value = {
      get later(): string {
        reads += 1;
        return 'x';
      },
    };
    const file = testFile().vars(value);
    expect(reads).toBe(0);
    expect(tree(file)).toEqual({ vars: { later: 'x' } });
    expect(reads).toBe(1);
  });
});

describe('keys', () => {
  it('writes id and name first, then the rest in call order', () => {
    const built = tree(
      testFile().tests(test('a').expect(status(200)).call('x#y').raw({ name: 'Late name' })),
    );
    expect(Object.keys((built as { tests: object[] }).tests[0] as object)).toEqual([
      'id',
      'name',
      'expect',
      'call',
    ]);
  });

  it('replaces a scalar key where it first stood', () => {
    const t = test('a').call('x#one').timeout('1s').call('x#two');
    expect(tree(testFile().tests(t))).toEqual({
      tests: [{ id: 'a', call: 'x#two', timeout: '1s' }],
    });
    expect(
      Object.keys((tree(testFile().tests(t)) as { tests: object[] }).tests[0] as object),
    ).toEqual(['id', 'call', 'timeout']);
  });

  it('merges vars, headers, query and save, and appends tags and lifecycle lists', () => {
    const t = test('a')
      .vars({ a: 1 })
      .vars({ b: 2, a: 3 })
      .headers({ x: '1' })
      .headers({ y: '2' })
      .query({ q: 'a' })
      .save({ s: 'one' })
      .save({ t: 'two' })
      .tags('t1')
      .tags('t2')
      .before(command('one'))
      .before(command('two'));
    expect(tree(testFile().tests(t))).toEqual({
      tests: [
        {
          id: 'a',
          vars: { a: 3, b: 2 },
          headers: { x: '1', y: '2' },
          query: { q: 'a' },
          save: { s: 'one', t: 'two' },
          tags: ['t1', 't2'],
          before: [{ command: 'one' }, { command: 'two' }],
        },
      ],
    });
  });

  it('drops undefined values and refuses numbers YAML cannot hold', () => {
    expect(tree(testFile().vars({ a: undefined, b: 1 }))).toEqual({ vars: { b: 1 } });
    expect(() => testFile().vars({ n: Number.NaN }).build()).toThrow(/no YAML form \(at vars\.n\)/);
    expect(() => testFile().vars({ n: Infinity }).build()).toThrow(TypeError);
  });

  it('raw() sets keys no method covers, as written', () => {
    const file = testFile().raw({ futureKey: { a: [1, 2] } });
    expect(tree(file)).toEqual({ futureKey: { a: [1, 2] } });
  });
});

describe('expect', () => {
  it('nests checks, and a later check at a path replaces the earlier one', () => {
    const t = test('a')
      .expect(status(200), body('id').exists())
      .expect(status(201), header('content-type').contains('json'));
    expect(tree(testFile().tests(t))).toEqual({
      tests: [
        {
          id: 'a',
          expect: {
            status: 201,
            body: { match: { id: { $exists: true } } },
            headers: { 'content-type': { $contains: 'json' } },
          },
        },
      ],
    });
  });

  it('adds custom checks up, and writes replace and other checks', () => {
    const t = test('a').expect(
      custom('checks.ts#one'),
      custom('checks.ts#two'),
      replace(),
      check(['errors'], []),
    );
    expect(
      (tree(testFile().tests(t)) as { tests: { expect: unknown }[] }).tests[0]?.expect,
    ).toEqual({
      custom: [{ function: 'checks.ts#one' }, { function: 'checks.ts#two' }],
      replace: true,
      errors: [],
    });
  });

  it('refuses a check subject with no matcher', () => {
    expect(() => test('a').expect(body('id'))).toThrow(/body\.match\.id needs a matcher/);
  });

  it('takes status codes, classes, several, or a matcher', () => {
    const at = (c: ReturnType<typeof status>): unknown =>
      (tree(testFile().tests(test('a').expect(c))) as { tests: { expect: { status: unknown } }[] })
        .tests[0]?.expect.status;
    expect(at(status(200))).toBe(200);
    expect(at(status('2xx'))).toBe('2xx');
    expect(at(status(204, 404))).toEqual([204, 404]);
    expect(at(status(is.gte(200).and(is.lt(300))))).toEqual({ $gte: 200, $lt: 300 });
    expect(() => status()).toThrow(/at least one code/);
  });

  it('poll.until takes checks like expect', () => {
    const t = test('a').poll({
      until: [status(200), body('ready').eq(true)],
      every: '1s',
      timeout: '30s',
    });
    expect((tree(testFile().tests(t)) as { tests: { poll: unknown }[] }).tests[0]?.poll).toEqual({
      until: { status: 200, body: { match: { ready: { $eq: true } } } },
      every: '1s',
      timeout: '30s',
    });
  });
});

describe('tests and actions', () => {
  it('lifts a call action into the test', () => {
    const t = test('a').call(call('users#get', { userId: 1 }).expect(status(200)));
    expect(tree(testFile().tests(t))).toEqual({
      tests: [{ id: 'a', call: 'users#get', vars: { userId: 1 }, expect: { status: 200 } }],
    });
  });

  it("refuses action-only keys in a test's call", () => {
    expect(() => test('a').call(call('users#get').id('g'))).toThrow(/cannot take id/);
    expect(() => test('a').call(call('users#get').cleanup(false).cache('1h'))).toThrow(
      /cleanup, cache/,
    );
  });

  it('writes each action kind with its kind key first', () => {
    const t = test('a').steps(
      call('users#create').id('made').cleanup(false),
      reuse('shared.flows#logsIn', { user: 'ada' }),
      fn('hooks/seed.ts#seed').saves('productId').saves('orderId'),
      command('echo hi').forEach([1, 2]).parallel(2),
      call('users#get').cache('1h', call('users#ping')),
    );
    expect((tree(testFile().tests(t)) as { tests: { steps: unknown }[] }).tests[0]?.steps).toEqual([
      { id: 'made', call: 'users#create', cleanup: false },
      { test: 'shared.flows#logsIn', vars: { user: 'ada' } },
      { function: 'hooks/seed.ts#seed', saves: ['productId', 'orderId'] },
      { command: 'echo hi', forEach: [1, 2], parallel: 2 },
      { call: 'users#get', cache: { for: '1h', verify: { call: 'users#ping' } } },
    ]);
    const first = (emit(testFile().tests(t)).match(/- id: made\n\s+call:/) ?? []).length;
    expect(first).toBe(1);
  });

  it('writes skip, allowFailure, reuseOnly, retry, repeat, examples and defaults', () => {
    const t = test('a')
      .skip('flaky upstream', '2027-01-31')
      .allowFailure(false)
      .reuseOnly()
      .retry({ max: 3, delay: '1s' })
      .repeat(2)
      .examples([{ n: 1 }])
      .defaults({ auth: 'admin', expect: [status(200)] });
    expect(tree(testFile().tests(t))).toEqual({
      tests: [
        {
          id: 'a',
          skip: { reason: 'flaky upstream', until: '2027-01-31' },
          allowFailure: false,
          reuseOnly: true,
          retry: { max: 3, delay: '1s' },
          repeat: 2,
          examples: [{ n: 1 }],
          defaults: { auth: 'admin', expect: { status: 200 } },
        },
      ],
    });
    expect(tree(testFile().tests(test('b').skip('later').allowFailure('known bug')))).toEqual({
      tests: [{ id: 'b', skip: 'later', allowFailure: 'known bug' }],
    });
  });

  it('writes auth as an ID or with its own vars', () => {
    expect(tree(testFile().tests(test('a').auth('admin')))).toEqual({
      tests: [{ id: 'a', auth: 'admin' }],
    });
    expect(tree(testFile().tests(test('a').auth('login', { user: v('name') })))).toEqual({
      tests: [{ id: 'a', auth: { use: 'login', vars: { user: '${var.name}' } } }],
    });
  });
});

describe('apis and files', () => {
  it('writes the method helpers, and get() drops a method set before', () => {
    const apis = apiFile().apis(
      api('a').put('/a'),
      api('b').patch('/b'),
      api('c').post('/c').get('/c2'),
      api('d').method('HEAD').path('/d'),
    );
    expect(tree(apis)).toEqual({
      apis: [
        { id: 'a', method: 'PUT', path: '/a' },
        { id: 'b', method: 'PATCH', path: '/b' },
        { id: 'c', path: '/c2' },
        { id: 'd', method: 'HEAD', path: '/d' },
      ],
    });
  });

  it('writes the api-only keys', () => {
    const a = api('a')
      .type('graphql')
      .httpRetry({ max: 2 })
      .saveOn([200, 201])
      .effect('change')
      .operationId('createUser')
      .beforeRequest('hooks/sign.ts#sign')
      .beforeRequest('hooks/trace.ts#trace')
      .afterResponse('hooks/log.ts#log')
      .deprecated();
    expect(tree(apiFile().apis(a))).toEqual({
      apis: [
        {
          id: 'a',
          type: 'graphql',
          http: { retry: { max: 2 } },
          saveOn: [200, 201],
          effect: 'change',
          operationId: 'createUser',
          beforeRequest: [{ function: 'hooks/sign.ts#sign' }, { function: 'hooks/trace.ts#trace' }],
          afterResponse: [{ function: 'hooks/log.ts#log' }],
          deprecated: true,
        },
      ],
    });
  });

  it('writes the file-level keys of an api file', () => {
    const file = apiFile('Users')
      .id('users')
      .type('http')
      .baseUrl('https://example.com')
      .auth('admin')
      .headers({ accept: 'application/json' })
      .openapi('specs/users.yaml')
      .vars({ a: 1 })
      .profiles({ id: 'staging', vars: { a: 2 } });
    expect(tree(file)).toEqual({
      id: 'users',
      name: 'Users',
      type: 'http',
      baseUrl: 'https://example.com',
      auth: 'admin',
      headers: { accept: 'application/json' },
      source: { openapi: 'specs/users.yaml' },
      vars: { a: 1 },
      profiles: [{ id: 'staging', vars: { a: 2 } }],
    });
  });

  it('writes the file-level keys of a test file', () => {
    const file = testFile()
      .beforeEach(command('a'))
      .afterEach(command('b'))
      .skip('not yet')
      .allowFailure('known', '2027-02-01');
    expect(tree(file)).toEqual({
      beforeEach: [{ command: 'a' }],
      afterEach: [{ command: 'b' }],
      skip: 'not yet',
      allowFailure: { reason: 'known', until: '2027-02-01' },
    });
  });

  it('emits text the YAML parser reads back to the same tree', () => {
    const file = testFile('Odd values').vars({
      colon: 'a: b',
      hash: '# no',
      yes: 'yes',
      num: '42',
      empty: '',
    });
    expect(parse(emit(file))).toEqual(tree(file));
  });
});

describe('call sites', () => {
  it.each([
    [
      '    at build (/Users/me/My Projects/api tests/users.vc.ts:12:7)',
      '/Users/me/My Projects/api tests/users.vc.ts',
    ],
    [
      '    at /Users/me/My Projects/api tests/users.vc.ts:12:7',
      '/Users/me/My Projects/api tests/users.vc.ts',
    ],
    [
      '    at async build (file:///Users/me/My%20Projects/users.vc.ts:12:7)',
      '/Users/me/My Projects/users.vc.ts',
    ],
    ['    at C:\\My Projects\\users.vc.ts:12:7', 'C:\\My Projects\\users.vc.ts'],
  ])('reads a frame with spaces in its path: %s', (frame, file) => {
    expect(parseFrame(frame)).toEqual({ file, line: 12, column: 7 });
  });

  it('skips frames that name no file', () => {
    expect(parseFrame('    at Array.map (<anonymous>)')).toBeUndefined();
    expect(parseFrame('    at node:internal/modules/run_main:1:2')).toBeUndefined();
  });

  it('records the line and column of the call that made each node', () => {
    const t = test('a') // SITE:test
      .call('users#get') // SITE:call
      .expect(status(200)); // SITE:status
    const built = testFile().tests(t).build(); // SITE:file
    expect(built.sites.get([])).toMatchObject({ file: HERE, line: lineOf(HERE, 'SITE:' + 'file') });
    expect(built.sites.get(['tests', 0])).toMatchObject({
      file: HERE,
      line: lineOf(HERE, 'SITE:' + 'test'),
    });
    expect(built.sites.get(['tests', 0, 'call'])?.line).toBe(lineOf(HERE, 'SITE:' + 'call'));
    expect(built.sites.get(['tests', 0, 'expect', 'status'])?.line).toBe(
      lineOf(HERE, 'SITE:' + 'status'),
    );
    expect(built.sites.get(['tests', 0, 'call'])?.column).toBeGreaterThan(1);
  });

  it('finds the nearest recorded ancestor of a path', () => {
    const built = testFile()
      .tests(test('a').vars({ deep: { er: 1 } }))
      .build();
    const site = built.sites.get(['tests', 0, 'vars']);
    expect(site).toBeDefined();
    expect(built.sites.nearest(['tests', 0, 'vars', 'deep', 'er'])).toEqual(site);
  });

  it('gives a file builder the module that called testFile() or apiFile()', () => {
    expect(testFile().site.file).toBe(HERE);
    expect(apiFile().site.file).toBe(HERE);
  });
});

describe('abortable', () => {
  it('rejects at once with the reason of a signal already aborted', async () => {
    const reason = new Error('stopped before it began');
    await expect(abortable(Promise.resolve('done'), AbortSignal.abort(reason))).rejects.toBe(
      reason,
    );
  });
});
