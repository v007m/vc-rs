import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import {
  type Plain,
  type Baseline,
  type ScoreEntry,
  type Summary,
  type Tools,
  ai,
  api,
  apiFile,
  bodyEquals,
  bodySize,
  body,
  call,
  cel,
  command,
  custom,
  error,
  errors,
  exitCode,
  file,
  fn,
  header,
  is,
  loadFile,
  messages,
  rate,
  receive,
  replace,
  reuse,
  schema,
  score,
  send,
  simUser,
  status,
  statusMessage,
  stderr,
  stdout,
  test,
  testFile,
  timing,
  trailer,
} from '../src/index.js';
import { BUILD, BuildContext, type Buildable, SiteMap } from '../src/builders/node.js';

/**
 * D339: every key the exported JSON Schemas allow has a builder that writes it. Each table lists,
 * per schema definition, a builder expression for each key that gives the map holding that key;
 * the test checks the table against the schema both ways, so a key added to a schema fails here
 * until a builder writes it.
 */

type Thunk = () => unknown;
type Table = Record<string, Record<string, Thunk>>;

const built = (node: Buildable): Plain => node[BUILD](new BuildContext([], new SiteMap()));
const at = (value: unknown, ...path: (string | number)[]): unknown =>
  path.reduce<unknown>((v, key) => (v as Record<string | number, unknown>)[key], value);

const fullTest = testFile('Users')
  .vars({ a: 1 })
  .profiles({ profile: 'eu', vars: { a: 2 } })
  .tags('users')
  .beforeAll(call('users#seed'))
  .afterAll(call('users#purge'))
  .beforeEach(call('users#reset'))
  .afterEach(call('users#check'))
  .skip('flaky', '2027-01-01')
  .allowFailure('known bug', '2027-01-01')
  .tests(test('getsUser').call('users#get'));

const action = (node: Buildable): Plain => built(node);
const testEntry = (node: Buildable): Plain => built(node);
const checks = (...items: Parameters<ReturnType<typeof test>['expect']>): unknown =>
  at(
    built(
      test('t')
        .call('a')
        .expect(...items),
    ),
    'expect',
  );

const fullTools: Tools = {
  shipped: 'shipped',
  fromFile: file('tools/order.json'),
  inTurn: { results: [{ status: 'processing' }, { status: 'shipped' }] },
  cancelOrder: {
    call: 'orders#cancel',
    vars: { orderId: '${tool.args.orderId}' },
    result: { ok: true },
  },
  failing: { error: 'unavailable' },
};

/** A simulated user with every key. */
const fullUser = simUser('users#customer', 'You want a refund.', { turns: 6, stop: 'DONE' });

/** The `tools` entry `name` of a looped call action. */
const toolEntry = (name: string): unknown =>
  at(built(call('a').loop().tools(fullTools)), 'tools', name);

const toolTable: Record<string, Thunk> = {
  $file: () => toolEntry('fromFile'),
  call: () => toolEntry('cancelOrder'),
  error: () => toolEntry('failing'),
  result: () => toolEntry('cancelOrder'),
  results: () => toolEntry('inTurn'),
  vars: () => toolEntry('cancelOrder'),
};

const fullApi = apiFile('Users')
  .type('http')
  .baseUrl('https://example.com')
  .auth('admin')
  .headers({ accept: 'application/json' })
  .vars({ a: 1 })
  .profiles({ profile: 'eu', vars: { a: 2 } })
  .openapi('specs/users.yaml', {
    include: ['/users/**'],
    operations: ['getUser'],
    headers: { authorization: 'token' },
  })
  .graphql({ path: '/graphql', schema: file('schema.graphql') })
  .grpc({ service: 'users.Users', proto: 'users.proto', reflection: false })
  .jsonrpc({ path: '/rpc' })
  .sse({ reconnect: true })
  .ai({ format: 'openai-chat', price: 'gpt-4o-mini' })
  .tools({ searchPolicy: 'Refunds take 5 days.' })
  .beforeRequest('/hooks/sign.ts#sign')
  .afterResponse('/hooks/log.ts#log')
  .apis(api('get').get('/users/{userId}'));

const apiEntry = (node: Buildable): Plain => built(node);

const customAi = (): Plain =>
  apiEntry(
    api('ask').ai({
      format: 'custom',
      price: 'rag-v3',
      paths: {
        text: 'answer',
        finishReason: 'status',
        contexts: 'sources[*].text',
        model: 'meta.model',
        vectors: 'data[*].embedding',
        toolCalls: { each: 'steps[*]', name: 'tool', args: 'input', id: 'callId' },
        usage: {
          inputTokens: 'meta.in',
          outputTokens: 'meta.out',
          cachedTokens: 'meta.cached',
          cacheWriteTokens: 'meta.cacheWrite',
          reasoningTokens: 'meta.reasoning',
        },
      },
    }),
  );

const each = (keys: string[], thunk: Thunk): Record<string, Thunk> =>
  Object.fromEntries(keys.map((key) => [key, thunk]));

const fullLoad = loadFile('Peak')
  .mix({ test: 'users.crud#getsUser', weight: 3, thresholds: { p95: is.lt('300ms') } })
  .stages({ duration: '1m', users: 20 })
  .thinkTime({ min: '1s', max: '3s' })
  .expect('all')
  .thresholds({
    p50: is.lt('100ms'),
    p90: is.lt('200ms'),
    p95: is.lt('300ms'),
    p99: is.lt('500ms'),
    max: is.lt('2s'),
    errorRate: is.lt(0.01),
    rps: is.gt(50),
    iterations: is.gt(100),
    firstTokenP50: is.lt('400ms'),
    firstTokenP95: is.lt('800ms'),
    firstTokenP99: is.lt('1s'),
    perTokenP95: is.lt('40ms'),
    outputTokens: is.gt(500),
    cost: is.lt(0.5),
  })
  .abortOn('errorRate');

/** One entry per scorer, together writing every key an entry takes. */
const scoreEntries: ScoreEntry[] = [
  {
    scorer: 'match',
    of: '${response.body}',
    threshold: 1,
    weight: 2,
    value: 'refund',
    mode: 'contains',
    caseSensitive: false,
  },
  { scorer: 'numeric', value: 42, tolerance: 0.01, relative: 0.05 },
  { scorer: 'similarity', value: 'Refunds take 30 days.', metric: 'bleu' },
  { scorer: 'toolCalls', expected: [{ name: 'lookupOrder' }], order: 'strict', allowExtra: true },
  { scorer: 'trajectory', expected: ['lookupOrder'], mode: 'inOrder' },
  {
    scorer: 'constraints',
    words: { min: 1, max: 9 },
    sentences: 3,
    paragraphs: 2,
    includes: ['refund'],
    excludes: ['guarantee'],
    json: true,
    bullets: 3,
    startsWith: 'Dear',
    endsWith: '?',
    case: 'lower',
    noCommas: true,
    loose: true,
  },
  { scorer: 'refusal', refused: true, phrases: ['I must decline'] },
  { scorer: 'leak', secret: 's3cret', limit: 0.9 },
  { scorer: 'choice', value: 'B', options: ['A', 'B'] },
  {
    scorer: 'judge',
    judge: 'judges#strict',
    rubric: 'correctness',
    mode: 'reference',
    question: '${var.question}',
    conversation: '${step.chat.ai.messages}',
    contexts: '${response.body.sources}',
    reference: 'Refunds take 5 to 7 working days.',
    against: '${step.baseline.ai.text}',
    criteria: 'Names the card.',
    samples: 3,
    logprobs: true,
  },
  { scorer: 'embedding', api: 'embeddings#small', expected: 'Refunds take 5 to 7 working days.' },
];
const scored = (entry: ScoreEntry): unknown => at(checks(score('x', entry)), 'scores', 'x');

const shared: Table = {
  authUse: {
    use: () => at(action(call('a').auth('login', { user: 'grace' })), 'auth'),
    vars: () => at(action(call('a').auth('login', { user: 'grace' })), 'auth'),
  },
  bodyExpect: {
    equals: () => at(checks(bodyEquals({ a: 1 })), 'body'),
    match: () => at(checks(body('$.id').exists()), 'body'),
    schema: () => at(checks(schema(file('user.json'))), 'body'),
    size: () => at(checks(bodySize().lt('1kb')), 'body'),
  },
  exchangeItem: {
    send: () => send({ type: 'join' }),
    receive: () => receive({ type: 'text' }),
  },
  expect: {
    ai: () => checks(ai({ text: { $contains: 'Paris' } })),
    body: () => checks(body('$.id').exists()),
    cel: () => checks(cel('sorted', 'true')),
    custom: () => checks(custom('/hooks/checks.ts#total')),
    error: () => checks(error({ code: -32001 })),
    errors: () => checks(errors([])),
    exitCode: () => checks(exitCode().equals(0)),
    headers: () => checks(header('content-type').contains('json')),
    messages: () => checks(messages({ $none: { type: 'close' } })),
    rate: () => checks(rate('outputTokens').gte(20)),
    replace: () => checks(replace(), status(200)),
    scores: () => checks(score('cites', { scorer: 'match', value: 'refund', threshold: 1 })),
    status: () => checks(status(200)),
    statusMessage: () => checks(statusMessage().equals('OK')),
    stderr: () => checks(stderr().equals('')),
    stdout: () => checks(stdout().contains('migrated')),
    timing: () => checks(timing('total').lt('1s')),
    trailers: () => checks(trailer('grpc-status').equals('0')),
  },
  rate: {
    outputTokens: () => at(checks(rate('outputTokens').gte(20)), 'rate'),
  },
  countRange: each(['max', 'min'], () =>
    at(scored({ scorer: 'constraints', words: { min: 1, max: 9 } }), 'words'),
  ),
  scoreEntry: Object.fromEntries(
    scoreEntries.flatMap((entry) => Object.keys(entry).map((key) => [key, () => scored(entry)])),
  ),
  script: {
    script: () => at(checks(custom('/hooks/checks.ts#total')), 'custom', 0),
  },
  profileVars: {
    profile: () => at(fullTest.build().tree, 'profiles', 0),
    vars: () => at(fullTest.build().tree, 'profiles', 0),
  },
  timing: Object.fromEntries(
    (
      [
        'connect',
        'dns',
        'download',
        'firstAnswerToken',
        'firstByte',
        'firstToken',
        'perToken',
        'tls',
        'total',
      ] as const
    ).map((phase) => [phase, () => at(checks(timing(phase).lt('1s')), 'timing')]),
  ),
};

const reasonUntil = (key: 'skip' | 'allowFailure'): Record<string, Thunk> => ({
  reason: () => at(fullTest.build().tree, key),
  until: () => at(fullTest.build().tree, key),
});

const entryKeys = [
  'ci',
  'diff',
  'distribution',
  'entropy',
  'excluded',
  'gap',
  'groupBaseline',
  'groupBy',
  'k',
  'kappa',
  'labels',
  'mean',
  'passAll',
  'passAny',
  'passRate',
  'tnr',
  'tpr',
  'worstGroup',
];
const metricKeys = ['cost', 'firstTokenP50', 'firstTokenP95', 'firstTokenP99', 'max'];
metricKeys.push('p50', 'p90', 'p95', 'p99', 'perTokenP95');
const fullSummary: Summary = {
  scores: {
    grounded: {
      passRate: is.gte('90%'),
      mean: is.gte(0.5),
      ci: 95,
      k: 3,
      passAny: is.gte('50%'),
      passAll: is.gte('50%'),
      groupBy: 'topic',
      groupBaseline: 'billing',
      gap: is.lte(0.1),
      worstGroup: is.gte(0.5),
      entropy: is.lte(1),
      distribution: { reference: { yes: 1 }, distance: is.lte(0.2) },
      diff: is.gte(-0.05),
      excluded: is.lte('10%'),
      labels: 'human',
      tpr: is.gte('80%'),
      tnr: is.gte('80%'),
      kappa: is.gte(0.6),
    },
  },
  overall: { mean: is.gte(0.8) },
  cluster: 'source',
  baseline: { cell: { model: 'o3' } },
  ...Object.fromEntries(metricKeys.map((key) => [key, is.lt(1)])),
};
const summaryPart =
  (...path: string[]): Thunk =>
  () =>
    at(built(test('t').call('a').summary(fullSummary)), 'summary', ...path);
const baselinePart =
  (baseline: Baseline): Thunk =>
  () =>
    at(built(test('t').call('a').summary({ baseline })), 'summary', 'baseline');
const keyed = (keys: string[], thunk: Thunk): Record<string, Thunk> =>
  Object.fromEntries(keys.map((key) => [key, thunk]));

const testTables: Table = {
  $root: Object.fromEntries(
    [
      'afterAll',
      'afterEach',
      'allowFailure',
      'beforeAll',
      'beforeEach',
      'name',
      'profiles',
      'skip',
      'tags',
      'tests',
      'vars',
    ].map((key) => [key, () => fullTest.build().tree]),
  ),
  action: {
    auth: () => action(call('a').auth('admin')),
    body: () => action(call('a').body({ a: 1 })),
    cache: () => action(call('a').cache('1h')),
    call: () => action(call('a')),
    cleanup: () => action(call('a').cleanup(false)),
    command: () => action(command('make seed')),
    exchange: () => action(call('a').exchange([send('hi')])),
    expect: () => action(call('a').expect(status(200))),
    forEach: () => action(call('a').forEach([1, 2])),
    headers: () => action(call('a').headers({ a: '1' })),
    id: () => action(call('a').id('made')),
    loop: () => action(call('a').loop({ max: 8 })),
    parallel: () => action(call('a').forEach([1, 2]).parallel(2)),
    poll: () => action(call('a').poll({ until: [status(200)], every: '1s', timeout: '30s' })),
    query: () => action(call('a').query({ q: 'x' })),
    repeat: () => action(call('a').repeat(2)),
    retry: () => action(call('a').retry(2)),
    save: () => action(call('a').save({ userId: body('$.id') })),
    saves: () => action(fn('/hooks/seed.ts#seed').saves('userId')),
    script: () => action(fn('/hooks/seed.ts#seed')),
    test: () => action(reuse('shared.flows#logsIn')),
    timeout: () => action(call('a').timeout('5s')),
    tools: () => action(call('a').loop().tools({ lookupOrder: 'shipped' })),
    vars: () => action(call('a', { a: 1 })),
  },
  agentLoop: each(['max', 'until', 'user'], () =>
    at(action(call('a').loop({ max: 8, until: [status(200)], user: fullUser })), 'loop'),
  ),
  simUser: each(['api', 'scenario', 'turns', 'stop'], () =>
    at(action(call('a').loop({ user: fullUser })), 'loop', 'user'),
  ),
  tool: toolTable,
  allowFailure: reasonUntil('allowFailure'),
  skip: reasonUntil('skip'),
  summary: keyed(['baseline', 'cluster', 'overall', 'scores', ...metricKeys], summaryPart()),
  summaryEntry: keyed(entryKeys, summaryPart('scores', 'grounded')),
  summaryDistribution: keyed(
    ['distance', 'reference'],
    summaryPart('scores', 'grounded', 'distribution'),
  ),
  summaryBaseline: {
    cell: baselinePart({ cell: { model: 'o3' } }),
    test: baselinePart({ test: 'support.answers#answersWithO3' }),
  },
  authUse: shared.authUse as Record<string, Thunk>,
  bodyExpect: shared.bodyExpect as Record<string, Thunk>,
  command: {
    args: () => at(action(command(['printf', 'hi'])), 'command'),
    background: () =>
      at(action(command('serve', { background: { ready: { log: 'up' } } })), 'command'),
    dir: () => at(action(command('make seed', { dir: 'db' })), 'command'),
    env: () => at(action(command('make seed', { env: { A: '1' } })), 'command'),
    run: () => at(action(command('make seed', { dir: 'db' })), 'command'),
  },
  background: {
    ready: () =>
      at(
        action(command('serve', { background: { ready: { port: 8080 } } })),
        'command',
        'background',
      ),
    within: () =>
      at(
        action(command('serve', { background: { ready: { log: 'up' }, within: '30s' } })),
        'command',
        'background',
      ),
  },
  ready: {
    log: () =>
      at(
        action(command('serve', { background: { ready: { log: 'up' } } })),
        'command',
        'background',
        'ready',
      ),
    port: () =>
      at(
        action(command('serve', { background: { ready: { port: 8080 } } })),
        'command',
        'background',
        'ready',
      ),
    url: () =>
      at(
        action(
          command('serve', { background: { ready: { url: 'http://localhost:8080/health' } } }),
        ),
        'command',
        'background',
        'ready',
      ),
  },
  cache: {
    for: () => at(action(call('a').cache('1h', call('b'))), 'cache'),
    verify: () => at(action(call('a').cache('1h', call('b'))), 'cache'),
  },
  exchangeItem: shared.exchangeItem as Record<string, Thunk>,
  expect: shared.expect as Record<string, Thunk>,
  script: shared.script as Record<string, Thunk>,
  poll: Object.fromEntries(
    ['every', 'timeout', 'until'].map((key) => [
      key,
      () =>
        at(action(call('a').poll({ until: [status(200)], every: '1s', timeout: '30s' })), 'poll'),
    ]),
  ),
  profileVars: shared.profileVars as Record<string, Thunk>,
  retry: {
    delay: () => at(action(call('a').retry({ max: 2, delay: '1s' })), 'retry'),
    max: () => at(action(call('a').retry({ max: 2, delay: '1s' })), 'retry'),
  },
  testDefaults: Object.fromEntries(
    ['auth', 'expect', 'headers', 'query'].map((key) => [
      key,
      () =>
        at(
          testEntry(
            test('t')
              .steps(call('a'))
              .defaults({
                auth: 'admin',
                headers: { a: '1' },
                query: { q: 'x' },
                expect: [status(200)],
              }),
          ),
          'defaults',
        ),
    ]),
  ),
  testEntry: {
    after: () => testEntry(test('t').call('a').after(call('b'))),
    allowFailure: () => testEntry(test('t').call('a').allowFailure('bug')),
    auth: () => testEntry(test('t').call('a').auth('admin')),
    before: () => testEntry(test('t').call('a').before(call('b'))),
    body: () => testEntry(test('t').call('a').body({ a: 1 })),
    call: () => testEntry(test('t').call('a')),
    defaults: () => testEntry(test('t').steps(call('a')).defaults({ auth: 'admin' })),
    examples: () =>
      testEntry(
        test('t')
          .call('a')
          .examples([{ a: 1 }]),
      ),
    exchange: () =>
      testEntry(
        test('t')
          .call('a')
          .exchange([receive({ type: 'text' })]),
      ),
    expect: () => testEntry(test('t').call('a').expect(status(200))),
    headers: () => testEntry(test('t').call('a').headers({ a: '1' })),
    id: () => testEntry(test('t').call('a')),
    name: () => testEntry(test('t', 'A test').call('a')),
    loop: () => testEntry(test('t').call('a').loop({ max: 4 })),
    tools: () => testEntry(test('t').call('a').loop().tools({ lookupOrder: 'shipped' })),
    poll: () =>
      testEntry(
        test('t')
          .call('a')
          .poll({ until: [status(200)], every: '1s', timeout: '30s' }),
      ),
    query: () => testEntry(test('t').call('a').query({ q: 'x' })),
    repeat: () => testEntry(test('t').call('a').repeat(3)),
    retry: () => testEntry(test('t').call('a').retry(2)),
    reuseOnly: () => testEntry(test('t').call('a').reuseOnly()),
    matrix: () =>
      testEntry(
        test('t')
          .call('a')
          .matrix({ model: ['o3', 'gpt-6'] }),
      ),
    summary: () => testEntry(test('t').call('a').summary(fullSummary)),
    save: () =>
      testEntry(
        test('t')
          .call('a')
          .save({ id: body('$.id') }),
      ),
    skip: () => testEntry(test('t').call('a').skip('later')),
    steps: () => testEntry(test('t').steps(call('a'))),
    tags: () => testEntry(test('t').call('a').tags('smoke')),
    timeout: () => testEntry(test('t').call('a').timeout('5s')),
    vars: () => testEntry(test('t').call('a', { a: 1 })),
  },
  rate: shared.rate as Record<string, Thunk>,
  countRange: shared.countRange as Record<string, Thunk>,
  scoreEntry: shared.scoreEntry as Record<string, Thunk>,
  timing: shared.timing as Record<string, Thunk>,
};

const apiTables: Table = {
  $root: Object.fromEntries(
    [
      'afterResponse',
      'ai',
      'apis',
      'auth',
      'baseUrl',
      'beforeRequest',
      'graphql',
      'grpc',
      'headers',
      'jsonrpc',
      'name',
      'profiles',
      'source',
      'sse',
      'tools',
      'type',
      'vars',
    ].map((key) => [key, () => fullApi.build().tree]),
  ),
  apiEntry: {
    afterResponse: () => apiEntry(api('a').afterResponse('/hooks/log.ts#log')),
    ai: () => apiEntry(api('a').ai({ format: 'anthropic' })),
    auth: () => apiEntry(api('a').auth('admin')),
    beforeRequest: () => apiEntry(api('a').beforeRequest('/hooks/sign.ts#sign')),
    body: () => apiEntry(api('a').body({ a: 1 })),
    cleanup: () => apiEntry(api('a').cleanup('users#delete', { userId: body('$.id') })),
    deprecated: () => apiEntry(api('a').deprecated()),
    effect: () => apiEntry(api('a').effect('change')),
    exchange: () => apiEntry(api('a').exchange([send('hi')])),
    expect: () => apiEntry(api('a').expect(status(200))),
    graphql: () => apiEntry(api('a').graphql('{ me { id } }')),
    grpc: () => apiEntry(api('a').grpc('GetUser')),
    headers: () => apiEntry(api('a').headers({ a: '1' })),
    http: () => apiEntry(api('a').httpRetry(2)),
    id: () => apiEntry(api('a')),
    jsonrpc: () => apiEntry(api('a').jsonrpc('users.get')),
    method: () => apiEntry(api('a').method('GET')),
    name: () => apiEntry(api('a', 'Gets a user')),
    operationId: () => apiEntry(api('a').operationId('getUser')),
    path: () => apiEntry(api('a').path('/users')),
    query: () => apiEntry(api('a').query({ q: 'x' })),
    save: () => apiEntry(api('a').save({ id: body('$.id') })),
    saveOn: () => apiEntry(api('a').saveOn(201)),
    sse: () => apiEntry(api('a').sse({ reconnect: false })),
    timeout: () => apiEntry(api('a').timeout('5s')),
    tools: () => apiEntry(api('a').tools({ lookupOrder: 'shipped' })),
    type: () => apiEntry(api('a').type('sse')),
    vars: () => apiEntry(api('a').vars({ a: 1 })),
  },
  aiBlock: each(['format', 'paths', 'price'], () => at(customAi(), 'ai')),
  aiPaths: each(
    ['contexts', 'finishReason', 'model', 'text', 'toolCalls', 'usage', 'vectors'],
    () => at(customAi(), 'ai', 'paths'),
  ),
  aiToolCalls: each(['args', 'each', 'id', 'name'], () =>
    at(customAi(), 'ai', 'paths', 'toolCalls'),
  ),
  aiUsage: each(
    ['cacheWriteTokens', 'cachedTokens', 'inputTokens', 'outputTokens', 'reasoningTokens'],
    () => at(customAi(), 'ai', 'paths', 'usage'),
  ),
  authUse: shared.authUse as Record<string, Thunk>,
  backoff: Object.fromEntries(
    ['delay', 'jitter', 'max'].map((key) => [
      key,
      () =>
        at(
          apiEntry(
            api('a').httpRetry({ max: 3, backoff: { delay: '100ms', max: '2s', jitter: true } }),
          ),
          'http',
          'retry',
          'backoff',
        ),
    ]),
  ),
  bodyExpect: shared.bodyExpect as Record<string, Thunk>,
  tool: toolTable,
  cleanup: {
    call: () => at(apiEntry(api('a').cleanup('users#delete', { a: 1 })), 'cleanup'),
    vars: () => at(apiEntry(api('a').cleanup('users#delete', { a: 1 })), 'cleanup'),
  },
  documentFile: {
    $file: () => at(apiEntry(api('a').graphql(file('me.graphql'))), 'graphql', 'document'),
  },
  exchangeItem: shared.exchangeItem as Record<string, Thunk>,
  expect: shared.expect as Record<string, Thunk>,
  script: shared.script as Record<string, Thunk>,
  graphql: {
    path: () => at(fullApi.build().tree, 'graphql'),
    schema: () => at(fullApi.build().tree, 'graphql'),
  },
  graphqlRequest: Object.fromEntries(
    ['document', 'operationName', 'variables'].map((key) => [
      key,
      () =>
        at(
          apiEntry(
            api('a').graphql('query Me { me { id } }', {
              operationName: 'Me',
              variables: { id: 1 },
            }),
          ),
          'graphql',
        ),
    ]),
  ),
  grpc: {
    proto: () => at(fullApi.build().tree, 'grpc'),
    reflection: () => at(fullApi.build().tree, 'grpc'),
    service: () => at(fullApi.build().tree, 'grpc'),
  },
  grpcRequest: { rpc: () => at(apiEntry(api('a').grpc('GetUser')), 'grpc') },
  http: { retry: () => at(apiEntry(api('a').httpRetry(2)), 'http') },
  httpRetry: Object.fromEntries(
    ['backoff', 'max', 'methods', 'on'].map((key) => [
      key,
      () =>
        at(
          apiEntry(
            api('a').httpRetry({ max: 3, on: [503], methods: ['GET'], backoff: { delay: '1s' } }),
          ),
          'http',
          'retry',
        ),
    ]),
  ),
  jsonrpc: { path: () => at(fullApi.build().tree, 'jsonrpc') },
  jsonrpcRequest: Object.fromEntries(
    ['method', 'params'].map((key) => [
      key,
      () => at(apiEntry(api('a').jsonrpc('users.get', { id: '1' })), 'jsonrpc'),
    ]),
  ),
  profileVars: {
    profile: () => at(fullApi.build().tree, 'profiles', 0),
    vars: () => at(fullApi.build().tree, 'profiles', 0),
  },
  source: Object.fromEntries(
    ['headers', 'include', 'openapi', 'operations'].map((key) => [
      key,
      () => at(fullApi.build().tree, 'source'),
    ]),
  ),
  sse: { reconnect: () => at(fullApi.build().tree, 'sse') },
  rate: shared.rate as Record<string, Thunk>,
  countRange: shared.countRange as Record<string, Thunk>,
  scoreEntry: shared.scoreEntry as Record<string, Thunk>,
  timing: shared.timing as Record<string, Thunk>,
};

const loadTables: Table = {
  $root: Object.fromEntries(
    ['abortOn', 'expect', 'mix', 'name', 'stages', 'thinkTime', 'thresholds'].map((key) => [
      key,
      () => fullLoad.build().tree,
    ]),
  ),
  mixEntry: Object.fromEntries(
    ['test', 'thresholds', 'weight'].map((key) => [key, () => at(fullLoad.build().tree, 'mix', 0)]),
  ),
  stage: {
    duration: () => at(fullLoad.build().tree, 'stages', 0),
    users: () => at(fullLoad.build().tree, 'stages', 0),
  },
  thinkTime: {
    max: () => at(fullLoad.build().tree, 'thinkTime'),
    min: () => at(fullLoad.build().tree, 'thinkTime'),
  },
  thresholds: Object.fromEntries(
    [
      'cost',
      'errorRate',
      'firstTokenP50',
      'firstTokenP95',
      'firstTokenP99',
      'iterations',
      'max',
      'outputTokens',
      'p50',
      'p90',
      'p95',
      'p99',
      'perTokenP95',
      'rps',
    ].map((key) => [key, () => at(fullLoad.build().tree, 'thresholds')]),
  ),
};

interface SchemaNode {
  properties?: Record<string, unknown>;
  oneOf?: SchemaNode[];
  anyOf?: SchemaNode[];
  allOf?: SchemaNode[];
  $defs?: Record<string, SchemaNode>;
}

/** The keys a schema node allows: its own properties and those of its alternatives. */
function keysOf(node: SchemaNode): string[] {
  const own = Object.keys(node.properties ?? {});
  const alternatives = [...(node.oneOf ?? []), ...(node.anyOf ?? []), ...(node.allOf ?? [])];
  const all = new Set([...own, ...alternatives.flatMap(keysOf)]);
  all.delete('$schema');
  return [...all].sort();
}

/** Each definition of a schema file, the root as `$root`, with the keys it allows. */
function definitions(kind: string): Record<string, string[]> {
  const path = fileURLToPath(new URL(`../../../schema/${kind}.schema.json`, import.meta.url));
  const root = JSON.parse(readFileSync(path, 'utf8')) as SchemaNode;
  const out: Record<string, string[]> = { $root: keysOf(root) };
  for (const [name, def] of Object.entries(root.$defs ?? {})) {
    const keys = keysOf(def);
    if (keys.length > 0) out[name] = keys;
  }
  return out;
}

const cases: [string, Table][] = [
  ['test', testTables],
  ['api', apiTables],
  ['load', loadTables],
];

describe.each(cases)('the %s schema maps onto the builders (D339)', (kind, table) => {
  const defs = definitions(kind);

  it('lists a builder for every definition and key, and none the schema lacks', () => {
    const listed = Object.fromEntries(
      Object.entries(table).map(([name, keys]) => [name, Object.keys(keys).sort()]),
    );
    expect(listed).toEqual(defs);
  });

  it.each(Object.entries(defs).flatMap(([name, keys]) => keys.map((key) => [name, key])))(
    '%s.%s is written by a builder',
    (name, key) => {
      const holder = table[name]?.[key]?.();
      expect(holder).toBeTypeOf('object');
      expect(Object.keys(holder as object)).toContain(key);
    },
  );
});
