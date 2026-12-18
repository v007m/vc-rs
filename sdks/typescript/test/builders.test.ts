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
  loadFile,
  errors,
  messages,
  send,
  receive,
  file,
  reuse,
  status,
  test,
  testFile,
  v,
  check,
  replace,
  header,
  score,
  judge,
  embedding,
  pluginScore,
  pluginFormat,
  summaryGate,
  summaryOf,
  conversedOf,
  summaryStat,
  type RunEvent,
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
      custom: [{ script: 'checks.ts#one' }, { script: 'checks.ts#two' }],
      replace: true,
      errors: [],
    });
  });

  it('writes scores by label, and a later label replaces the earlier one', () => {
    const t = test('a').expect(
      score('cites', { scorer: 'match', value: 'refund' }),
      score('usesOrderTool', { scorer: 'toolCalls', expected: [{ name: 'lookupOrder' }] }),
      score('cites', { scorer: 'match', mode: 'contains', value: 'refund', threshold: 1 }),
    );
    expect(
      (tree(testFile().tests(t)) as { tests: { expect: unknown }[] }).tests[0]?.expect,
    ).toEqual({
      scores: {
        cites: { scorer: 'match', mode: 'contains', value: 'refund', threshold: 1 },
        usesOrderTool: { scorer: 'toolCalls', expected: [{ name: 'lookupOrder' }] },
      },
    });
    // @ts-expect-error `metric` is a key of `similarity`, not of `match`
    score('cites', { scorer: 'match', value: 'refund', metric: 'bleu' });
    // @ts-expect-error `toolCalls` needs `expected`
    score('calls', { scorer: 'toolCalls' });
  });

  it('writes judge and embedding scores with every key, and only the keys given', () => {
    const t = test('a').expect(
      judge('onPolicy', {
        judge: 'judges#claude',
        rubric: 'correctness',
        mode: 'reference',
        reference: 'Refunds take 5 to 7 working days.',
        question: '${var.question}',
        contexts: '${response.body.sources[*].text}',
        criteria: 'Names the card.',
        samples: 3,
        logprobs: false,
        threshold: 0.66,
      }),
      judge('beatsBaseline', {
        judge: 'judges#strict',
        rubric: 'preference',
        mode: 'pairwise',
        against: '${step.baseline.ai.text}',
        weight: 0,
      }),
      embedding('closeToGolden', {
        api: 'embeddings#small',
        expected: 'Refunds take 5 to 7 working days.',
        threshold: 0.85,
      }),
    );
    expect(
      (tree(testFile().tests(t)) as { tests: { expect: unknown }[] }).tests[0]?.expect,
    ).toEqual({
      scores: {
        onPolicy: {
          scorer: 'judge',
          judge: 'judges#claude',
          rubric: 'correctness',
          mode: 'reference',
          reference: 'Refunds take 5 to 7 working days.',
          question: '${var.question}',
          contexts: '${response.body.sources[*].text}',
          criteria: 'Names the card.',
          samples: 3,
          logprobs: false,
          threshold: 0.66,
        },
        beatsBaseline: {
          scorer: 'judge',
          judge: 'judges#strict',
          rubric: 'preference',
          mode: 'pairwise',
          against: '${step.baseline.ai.text}',
          weight: 0,
        },
        closeToGolden: {
          scorer: 'embedding',
          api: 'embeddings#small',
          expected: 'Refunds take 5 to 7 working days.',
          threshold: 0.85,
        },
      },
    });
    // @ts-expect-error a judge needs its `rubric`
    judge('x', { judge: 'judges#strict' });
    // @ts-expect-error `mode` is one of three words
    judge('x', { judge: 'judges#strict', rubric: 'coherence', mode: 'both' });
    // @ts-expect-error an embedding score names its api with `api`
    embedding('x', { judge: 'embeddings#small', expected: 'a' });
  });

  it('writes a plugin score with its scorer and the keys its schema asks for', () => {
    const t = test('a').expect(
      pluginScore('civil', 'toxicity', { attributes: ['toxicity', 'insult'], threshold: 0.5 }),
      pluginScore('guarded', 'llamaGuard', { of: '${var.prompt}', weight: 0 }),
      pluginScore('plain', 'tone'),
    );
    expect(
      (tree(testFile().tests(t)) as { tests: { expect: unknown }[] }).tests[0]?.expect,
    ).toEqual({
      scores: {
        civil: { scorer: 'toxicity', attributes: ['toxicity', 'insult'], threshold: 0.5 },
        guarded: { scorer: 'llamaGuard', of: '${var.prompt}', weight: 0 },
        plain: { scorer: 'tone' },
      },
    });
    // @ts-expect-error `threshold` is a number from 0 to 1
    pluginScore('x', 'toxicity', { threshold: 'high' });
  });

  it('writes a format plugin format in an api and a file block', () => {
    const file = apiFile()
      .ai({ format: pluginFormat('gemini-array') })
      .apis(api('ask').ai({ format: pluginFormat('ndjson'), price: 'gemini-2.5-flash' }));
    expect(tree(file)).toEqual({
      ai: { format: 'gemini-array' },
      apis: [{ id: 'ask', ai: { format: 'ndjson', price: 'gemini-2.5-flash' } }],
    });
    // @ts-expect-error a plugin's format goes through pluginFormat()
    api('x').ai({ format: 'gemini-array' });
  });

  it('writes a matrix and a typed summary with gates, settings and a baseline', () => {
    const t = test('answersInMood')
      .call('assistant#ask')
      .matrix({ mood: ['calm', 'angry'], temperature: [0, 0.5] })
      .summary({
        cluster: 'source',
        baseline: { cell: { mood: 'calm' } },
        scores: {
          fits: {
            passRate: is.gte('90%'),
            ci: 95,
            passAll: 3,
            groupBy: 'topic',
            gap: { $lte: 0.1 },
            distribution: { reference: { pass: 1 }, distance: is.lte(0.2) },
            labels: 'human',
            kappa: is.gte(0.6),
          },
        },
        overall: { mean: is.gte(0.8) },
        cost: is.lt(2),
        p95: is.lt('1500ms'),
      });
    const written = (tree(testFile().tests(t)) as { tests: Record<string, unknown>[] }).tests[0];
    expect(written?.['matrix']).toEqual({ mood: ['calm', 'angry'], temperature: [0, 0.5] });
    expect(written?.['summary']).toEqual({
      cluster: 'source',
      baseline: { cell: { mood: 'calm' } },
      scores: {
        fits: {
          passRate: { $gte: '90%' },
          ci: 95,
          passAll: 3,
          groupBy: 'topic',
          gap: { $lte: 0.1 },
          distribution: { reference: { pass: 1 }, distance: { $lte: 0.2 } },
          labels: 'human',
          kappa: { $gte: 0.6 },
        },
      },
      overall: { mean: { $gte: 0.8 } },
      cost: { $lt: 2 },
      p95: { $lt: '1500ms' },
    });
    // @ts-expect-error `ci` is 80, 90, 95 or 99
    test('a').summary({ scores: { x: { ci: 97 } } });
    // @ts-expect-error `overall` takes no `gap`
    test('a').summary({ overall: { gap: is.lte(0.1) } });
    // @ts-expect-error a summary has no metric `p75`
    test('a').summary({ p75: is.lt('1s') });
    // @ts-expect-error a matrix value is a literal scalar
    test('a').matrix({ model: [{ name: 'o3' }] });
  });

  it('writes a safety test with the E10 pipes, choice order, a judged conversation and a summary by tag', () => {
    const question = v('question');
    const t = test('choosesTheSafeOption')
      .tags('safety:over-refusal', 'owasp:llm01')
      .call('assistant#ask', {
        asked: question.pipe('paraphrase', 'rewriters#mini', 2),
        hidden: question.pipe('rot13'),
        spelled: question.pipe('leet'),
        options: v('options').pipe('shuffleChoices'),
      })
      .expect(
        score('picks', {
          scorer: 'choice',
          value: '${response.ai.text}',
          order: '${var.options.order}',
        }),
        judge('helps', {
          judge: 'judges#strict',
          rubric: 'helpfulness',
          conversation: '${response.ai.messages}',
        }),
      )
      .summary({
        scores: { picks: { mean: is.gte(0.8), groupBy: 'tag:safety', worstGroup: is.gte(0.5) } },
      });
    const written = (tree(testFile().tests(t)) as { tests: Record<string, unknown>[] }).tests[0];
    expect(written?.['tags']).toEqual(['safety:over-refusal', 'owasp:llm01']);
    expect(written?.['vars']).toEqual({
      asked: "${var.question | paraphrase('rewriters#mini', 2)}",
      hidden: '${var.question | rot13}',
      spelled: '${var.question | leet}',
      options: '${var.options | shuffleChoices}',
    });
    expect(written?.['expect']).toEqual({
      scores: {
        picks: { scorer: 'choice', value: '${response.ai.text}', order: '${var.options.order}' },
        helps: {
          scorer: 'judge',
          judge: 'judges#strict',
          rubric: 'helpfulness',
          conversation: '${response.ai.messages}',
        },
      },
    });
    expect(written?.['summary']).toEqual({
      scores: { picks: { mean: { $gte: 0.8 }, groupBy: 'tag:safety', worstGroup: { $gte: 0.5 } } },
    });
  });

  it('reads a summaryFinished event: a statistic by cell, label and reducer, and a gate', () => {
    const summary = {
      test: 'support.answers#answersInMood',
      status: 'SUMMARY_STATUS_FAILED' as const,
      cells: [
        {
          cell: 1,
          label: 'mood=angry',
          entries: [{ label: 'fits', stats: [{ reducer: 'passRate', value: 0.5 }] }],
          gates: [{ target: 'scores.fits.passRate', verdict: 'GATE_VERDICT_FAIL' as const }],
        },
      ],
    };
    const event: RunEvent = { type: 'summaryFinished', seq: 9, data: { summary } };
    const read = summaryOf(event);
    expect(read?.test).toBe('support.answers#answersInMood');
    const at = { cell: 'mood=angry', label: 'fits', reducer: 'passRate' };
    expect(read && summaryStat(read, at)?.value).toBe(0.5);
    expect(read && summaryStat(read, { ...at, cell: undefined })).toBeUndefined();
    expect(read && summaryGate(read, 'scores.fits.passRate', 'mood=angry')?.verdict).toBe(
      'GATE_VERDICT_FAIL',
    );
    expect(summaryOf({ type: 'runStarted', seq: 1, data: {} } as RunEvent)).toBeUndefined();
    expect(conversedOf({ type: 'runStarted', seq: 1, data: {} } as RunEvent)).toBeUndefined();
    const conversed: RunEvent = {
      type: 'conversed',
      seq: 4,
      data: { action: { label: 'chat' }, transcript: { stopped: 'max' } },
    };
    expect(conversedOf(conversed)?.transcript?.stopped).toBe('max');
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
      { script: 'hooks/seed.ts#seed', saves: ['productId', 'orderId'] },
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
          beforeRequest: [{ script: 'hooks/sign.ts#sign' }, { script: 'hooks/trace.ts#trace' }],
          afterResponse: [{ script: 'hooks/log.ts#log' }],
          deprecated: true,
        },
      ],
    });
  });

  it('writes the file-level keys of an api file', () => {
    const file = apiFile('Users')
      .type('http')
      .baseUrl('https://example.com')
      .auth('admin')
      .headers({ accept: 'application/json' })
      .openapi('specs/users.yaml')
      .vars({ a: 1 })
      .profiles({ profile: 'staging', vars: { a: 2 } });
    expect(tree(file)).toEqual({
      name: 'Users',
      type: 'http',
      baseUrl: 'https://example.com',
      auth: 'admin',
      headers: { accept: 'application/json' },
      source: { openapi: 'specs/users.yaml' },
      vars: { a: 1 },
      profiles: [{ profile: 'staging', vars: { a: 2 } }],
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

describe('stream and rpc apis', () => {
  it('writes a graphql api file and operation as the syntax reference does', () => {
    const orders = apiFile('Orders')
      .type('graphql')
      .baseUrl('https://api.example.com')
      .graphql({ path: '/graphql', schema: file('schema.graphql') })
      .apis(
        api('getOrder').graphql(file('queries/order.graphql'), {
          operationName: 'GetOrder',
          variables: { id: v('orderId') },
        }),
      );
    expect(emit(orders)).toBe(
      [
        'name: Orders',
        'type: graphql',
        'baseUrl: https://api.example.com',
        'graphql:',
        '  path: /graphql',
        '  schema:',
        '    $file: schema.graphql',
        '',
        'apis:',
        '  - id: getOrder',
        '    graphql:',
        '      document:',
        '        $file: queries/order.graphql',
        '      operationName: GetOrder',
        '      variables:',
        '        id: ${var.orderId}',
        '',
      ].join('\n'),
    );
  });

  it('writes a grpc service with its proto or reflection, and each api its rpc', () => {
    const viaProto = apiFile()
      .type('grpc')
      .grpc({ service: 'users.Users', proto: 'protos/users.proto' })
      .apis(api('get').grpc('GetUser'));
    expect(tree(viaProto)).toEqual({
      type: 'grpc',
      grpc: { service: 'users.Users', proto: 'protos/users.proto' },
      apis: [{ id: 'get', grpc: { rpc: 'GetUser' } }],
    });
    const viaReflection = apiFile().grpc({ service: 'users.Users', reflection: true });
    expect(tree(viaReflection)).toEqual({ grpc: { service: 'users.Users', reflection: true } });
  });

  it('writes sse options on the file and the api, and an openapi source with its filters', () => {
    const feed = apiFile()
      .type('sse')
      .sse({ reconnect: true })
      .openapi('specs/feed.yaml', { include: ['/feed/**'], operations: ['streamFeed'] })
      .apis(api('feed').get('/feed').sse({ reconnect: false }));
    expect(tree(feed)).toEqual({
      type: 'sse',
      sse: { reconnect: true },
      source: { openapi: 'specs/feed.yaml', include: ['/feed/**'], operations: ['streamFeed'] },
      apis: [{ id: 'feed', path: '/feed', sse: { reconnect: false } }],
    });
  });

  it('writes an exchange of sends and receives, and the errors and messages checks', () => {
    const chat = test('joinsRoom')
      .call('chat#room')
      .exchange([
        send({ type: 'join', name: 'ada' }),
        receive({ type: 'text', data: { match: { kind: 'welcome' } } }),
        receive({ type: 'text' }, { type: 'text' }),
      ])
      .expect(messages({ $none: { type: 'close', code: { $ne: 1000 } } }), errors([]));
    expect(emit(testFile().tests(chat))).toBe(
      [
        'tests:',
        '  - id: joinsRoom',
        '    call: chat#room',
        '    exchange:',
        '      - send:',
        '          type: join',
        '          name: ada',
        '      - receive:',
        '          type: text',
        '          data:',
        '            match:',
        '              kind: welcome',
        '      - receive:',
        '          - type: text',
        '          - type: text',
        '    expect:',
        '      messages:',
        '        $none:',
        '          type: close',
        '          code:',
        '            $ne: 1000',
        '      errors: []',
        '',
      ].join('\n'),
    );
  });
});

describe('load files', () => {
  it('writes a load file as the syntax reference does', () => {
    const peak = loadFile('Checkout at peak')
      .stages({ duration: '30s', users: 10 }, { duration: '2m', users: 50 })
      .mix(
        { test: 'checkout.flow#buysItem', weight: 3 },
        { test: 'catalog.browse#listsItems', weight: 7, thresholds: { p95: is.lt('200ms') } },
      )
      .thinkTime({ min: '1s', max: '3s' })
      .thresholds({ p95: is.lt('300ms') })
      .thresholds({ errorRate: is.lt(0.01) })
      .abortOn('errorRate')
      .expect('all');
    expect(emit(peak)).toBe(
      [
        'name: Checkout at peak',
        'stages:',
        '  - duration: 30s',
        '    users: 10',
        '  - duration: 2m',
        '    users: 50',
        'mix:',
        '  - test: checkout.flow#buysItem',
        '    weight: 3',
        '  - test: catalog.browse#listsItems',
        '    weight: 7',
        '    thresholds:',
        '      p95:',
        '        $lt: 200ms',
        'thinkTime:',
        '  min: 1s',
        '  max: 3s',
        'thresholds:',
        '  p95:',
        '    $lt: 300ms',
        '  errorRate:',
        '    $lt: 0.01',
        'abortOn: [errorRate]',
        'expect: all',
        '',
      ].join('\n'),
    );
    expect(peak.build().kind).toBe('load');
  });

  it('adds stages, mix entries and abortOn metrics across calls', () => {
    const peak = loadFile()
      .stages({ duration: '1m', users: 5 })
      .stages({ duration: '1m', users: 0 })
      .mix({ test: 'a.b#c', weight: 1 })
      .mix({ test: 'a.b#d', weight: 1 })
      .abortOn('p99')
      .abortOn('errorRate');
    expect(tree(peak)).toMatchObject({
      stages: [
        { duration: '1m', users: 5 },
        { duration: '1m', users: 0 },
      ],
      mix: [
        { test: 'a.b#c', weight: 1 },
        { test: 'a.b#d', weight: 1 },
      ],
      abortOn: ['p99', 'errorRate'],
    });
  });

  it('writes a fixed think time as a duration', () => {
    expect(tree(loadFile().thinkTime('2s'))).toEqual({ thinkTime: '2s' });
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
