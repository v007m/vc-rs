import { existsSync, mkdtempSync, readFileSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runInThisContext } from 'node:vm';
import { describe, expect, it, vi } from 'vitest';
import {
  CompileError,
  ConnectionError,
  OptionError,
  EngineError,
  RpcError,
  SidecarError,
  VersionMismatchError,
  api,
  apiFile,
  call,
  custom,
  fn,
  project,
  status,
  summaryStat,
  toolNames,
  transcriptOf,
  test,
  testFile,
  type InlineFunction,
  type ProjectOptions,
  type RunEvent,
} from '../src/index.js';
import { type HookRequest } from '../src/hooks.js';
import { sidecarArgs, startSidecar, vcBinary } from '../src/rpc/sidecar.js';
import { lineOf } from './helpers.js';

/** The fake sidecar's FAKE_VC_LOG_FILE entries. */
const logged = (path: string): unknown[] =>
  existsSync(path)
    ? readFileSync(path, 'utf8')
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line) as unknown)
    : [];

const HERE = fileURLToPath(import.meta.url);
const FAKE = fileURLToPath(new URL('./fixtures/fake-vc.mjs', import.meta.url));

function fake(mode = '', extra: Partial<ProjectOptions> = {}) {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-sdk-')));
  const env = { ...process.env, VIBRANIUM_BIN: FAKE, FAKE_VC_MODE: mode, ...extra.env };
  return project({ ...extra, root, env });
}

/** Whether a process is still running. */
function alive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

/** The fake echoes what it got in a warning's message. */
const echoed = (event: RunEvent | undefined): string =>
  event?.type === 'warned' ? (event.data.warning?.message ?? '') : '';

const broken = () =>
  testFile('Broken').tests(
    test('callsNothing')
      .call('BROKEN') // SITE:broken
      .expect(status(200)),
  );

describe('sidecar', () => {
  it('needs VIBRANIUM_BIN and never looks on PATH', async () => {
    expect(() => vcBinary({ PATH: '/usr/bin' })).toThrow(/VIBRANIUM_BIN is not set/);
    expect(() => vcBinary({ VIBRANIUM_BIN: '' })).toThrow(SidecarError);
    const root = mkdtempSync(join(tmpdir(), 'vc-sdk-'));
    await expect(
      project({ root, env: { PATH: process.env['PATH'] ?? '' } }).listRuns(),
    ).rejects.toThrow(/VIBRANIUM_BIN is not set/);
  });

  it('starts `vc sdk serve` in the project root with the default profile and sets', async () => {
    await using p = fake('', { profile: ['ci', 'eu'], sets: { userId: 'u1', limit: 3, on: true } });
    await p.listRuns();
    expect(JSON.parse(p.vcVersion ?? '')).toEqual({
      argv: [
        'sdk',
        'serve',
        '--profile',
        'ci,eu',
        '--set',
        'userId=u1',
        '--set',
        'limit=3',
        '--set',
        'on=true',
      ],
      cwd: p.root,
    });
    expect(sidecarArgs({ root: '/' })).toEqual(['sdk', 'serve']);
  });

  it('refuses a vc of another contract major', async () => {
    const p = fake('major');
    const error = await p.listRuns().catch((e: unknown) => e);
    expect(error).toBeInstanceOf(VersionMismatchError);
    expect((error as Error).message).toMatch(
      /vc speaks engine contract 2.0.0, this SDK speaks 1.0.0/,
    );
  });

  it('maps a refused initialize to VersionMismatchError and stops the sidecar', async () => {
    const pidFile = join(mkdtempSync(join(tmpdir(), 'vc-sdk-pid-')), 'pid');
    const p = fake('refuse', { env: { FAKE_VC_PID_FILE: pidFile } });
    const error = await p.listRuns().catch((e: unknown) => e);
    expect(error).toBeInstanceOf(VersionMismatchError);
    expect((error as Error).message).toMatch(
      /vc speaks engine contract 2\.0\.0, this SDK speaks 1\.0\.0/,
    );
    expect(alive(Number(readFileSync(pidFile, 'utf8')))).toBe(false);
  });

  it('keeps any other refused initialize an RpcError, and stops the sidecar', async () => {
    const pidFile = join(mkdtempSync(join(tmpdir(), 'vc-sdk-pid-')), 'pid');
    const p = fake('badinit', { env: { FAKE_VC_PID_FILE: pidFile } });
    const error = await p.listRuns().catch((e: unknown) => e);
    expect(error).toBeInstanceOf(RpcError);
    expect(error).not.toBeInstanceOf(VersionMismatchError);
    expect(error).toMatchObject({ code: -32602, message: 'initialize needs a contractVersion' });
    expect(alive(Number(readFileSync(pidFile, 'utf8')))).toBe(false);
  });

  it('warns when the sidecar sends an error with a null id, and goes on', async () => {
    const warned = vi.spyOn(process, 'emitWarning').mockImplementation(() => undefined);
    try {
      await using p = fake('nullid');
      await expect(p.listRuns()).resolves.toBeDefined();
      expect(warned).toHaveBeenCalledWith(
        'the sidecar refused a message: the message is not JSON (-32700)',
        { code: 'VIBRANIUM_REFUSED' },
      );
      await expect(p.listRuns()).resolves.toBeDefined();
    } finally {
      warned.mockRestore();
    }
  });

  it('drops a broken sidecar, stops it, and starts a new one on the next call', async () => {
    const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-sdk-')));
    const pidFile = join(root, 'pid');
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      VIBRANIUM_BIN: FAKE,
      FAKE_VC_MODE: 'badframe',
      FAKE_VC_PID_FILE: pidFile,
    };
    await using p = project({ root, env });
    await expect(p.listRuns()).rejects.toThrow(ConnectionError);
    const first = Number(readFileSync(pidFile, 'utf8'));
    env['FAKE_VC_MODE'] = '';
    await expect(p.run()).resolves.toMatchObject({ ok: true });
    const second = Number(readFileSync(pidFile, 'utf8'));
    expect(second).not.toBe(first);
    await vi.waitFor(() => expect(alive(first)).toBe(false));
    expect(alive(second)).toBe(true);
  });

  it('compiles a queued operation on the sidecar that replaced a broken one', async () => {
    const pidFile = join(mkdtempSync(join(tmpdir(), 'vc-sdk-pid-')), 'pid');
    await using p = fake('', { env: { FAKE_VC_RUN_DELAY_MS: '300', FAKE_VC_PID_FILE: pidFile } });
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const holding = Array.from({ length: 64 }, () => p.run().catch((error: unknown) => error));
    const queued = p.run();
    const first = await vi.waitFor(() => Number(readFileSync(pidFile, 'utf8')));
    await new Promise((resolve) => setTimeout(resolve, 100));
    process.kill(first, 'SIGKILL');
    expect((await Promise.all(holding)).every((e) => e instanceof ConnectionError)).toBe(true);
    await expect(queued).resolves.toMatchObject({ ok: true });
    expect(Number(readFileSync(pidFile, 'utf8'))).not.toBe(first);
  });

  it('drops the sidecar when a release fails, so the pins it held go with it', async () => {
    const pidFile = join(mkdtempSync(join(tmpdir(), 'vc-sdk-pid-')), 'pid');
    await using p = fake('norelease', { env: { FAKE_VC_PID_FILE: pidFile } });
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    await expect(p.run()).resolves.toMatchObject({ ok: true });
    const first = Number(readFileSync(pidFile, 'utf8'));
    await vi.waitFor(() => expect(alive(first)).toBe(false));
    await expect(p.check()).resolves.toEqual([]);
    expect(Number(readFileSync(pidFile, 'utf8'))).not.toBe(first);
  });

  it('keeps at most 64 requests in flight, the most vc sdk serve runs at once', async () => {
    await using p = fake('', { env: { FAKE_VC_RUN_DELAY_MS: '600' } });
    const runs = Array.from({ length: 70 }, () => p.run());
    const others = Array.from({ length: 10 }, () => [p.listRuns(), p.call('users#get')]).flat();
    expect((await Promise.all(runs)).every((run) => run.ok)).toBe(true);
    await Promise.all(others);
  });

  it('retries a busy answer a few times, with backoff', async () => {
    await using once = fake('', { env: { FAKE_VC_BUSY: '3' } });
    await expect(once.listRuns()).resolves.toBeDefined();
    await using always = fake('', { env: { FAKE_VC_BUSY: '100' } });
    const error = await always.listRuns().catch((e: unknown) => e);
    expect(error).toBeInstanceOf(RpcError);
    expect(error).toMatchObject({ code: -32001, message: expect.stringMatching(/\(refusal 5\)$/) });
  });

  it('fails only the run with a malformed event, and another run at once completes', async () => {
    const pidFile = join(mkdtempSync(join(tmpdir(), 'vc-sdk-pid-')), 'pid');
    await using p = fake('', { env: { FAKE_VC_RUN_DELAY_MS: '20', FAKE_VC_PID_FILE: pidFile } });
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const [bad, good] = await Promise.allSettled([p.run({ select: 'malformed' }), p.run()]);
    const pid = readFileSync(pidFile, 'utf8');
    expect(bad.status === 'rejected' && String(bad.reason)).toMatch(/malformed/);
    expect(good).toMatchObject({ status: 'fulfilled', value: { ok: true } });
    await expect(p.listRuns()).resolves.toEqual({ runs: [] });
    expect(readFileSync(pidFile, 'utf8')).toBe(pid);
  });

  it('reports how the sidecar died, with its stderr', async () => {
    const p = fake('exit');
    await expect(p.listRuns()).rejects.toThrow(
      /sdk serve exited with code 3:\nboom: no project here/,
    );
    const missing = project({ root: tmpdir(), env: { VIBRANIUM_BIN: '/nonexistent/vc' } });
    await expect(missing.listRuns()).rejects.toThrow(/could not start \/nonexistent\/vc: .*ENOENT/);
  });

  it('starts again after a failed start', async () => {
    const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-sdk-')));
    const env: NodeJS.ProcessEnv = { ...process.env, VIBRANIUM_BIN: FAKE, FAKE_VC_MODE: 'exit' };
    await using p = project({ root, env });
    await expect(p.listRuns()).rejects.toThrow(SidecarError);
    env['FAKE_VC_MODE'] = '';
    await expect(p.listRuns()).resolves.toEqual({ runs: [] });
  });

  it('fails cleanly on a sidecar that breaks the framing', async () => {
    const p = fake('garbage');
    await expect(p.listRuns()).rejects.toThrow(
      /sdk serve broke the protocol: the sidecar broke the framing/,
    );
    await p.close();
  });

  it('reads messages written a byte at a time', async () => {
    await using p = fake('trickle');
    await expect(p.listRuns()).resolves.toEqual({ runs: [] });
  });

  it('surfaces engine errors with their Connect code', async () => {
    await using p = fake();
    const error = await p.getRun(404).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(EngineError);
    expect(error).toMatchObject({ connectCode: 'not_found', message: 'no run 404' });
  });
});

describe('inline callbacks (tier 3)', () => {
  /** The answers the fake warns once it has invoked every callback of the run's program. */
  async function answers(p: ReturnType<typeof fake>, select?: string): Promise<unknown[]> {
    const events: RunEvent[] = [];
    for await (const event of p.run(select ? { select } : {}).events()) events.push(event);
    return JSON.parse(echoed(events[0])) as unknown[];
  }

  const ORDERS = 'services/orders/inline.vc.ts';

  it('writes each function as callback:<id> and answers callback.invoke with its value', async () => {
    await using p = fake('callback');
    const seed: InlineFunction = async ({ vars }) => ({ seeded: vars['n'] ?? null });
    p.add(
      testFile('Inline').tests(
        test('seeds').steps(
          fn(seed),
          call('orders#create').expect(custom(() => true)),
          fn(seed),
          fn(() => undefined),
        ),
      ),
      ORDERS,
    );
    const text = p.files().get('.vibranium/build/ts/services/orders/inline.test.yaml') ?? '';
    expect(text.match(/callback:cb\d/g)).toEqual([
      'callback:cb1',
      'callback:cb2',
      'callback:cb1',
      'callback:cb3',
    ]);
    expect(await answers(p)).toEqual([
      { result: { seeded: 0 } },
      { result: true },
      { result: null },
    ]);
  });

  it('takes inline beforeRequest and afterResponse hooks on an api file and an api', async () => {
    await using p = fake('callback');
    const sign = ({ request }: { request: HookRequest }) => ({
      ...request,
      headers: { ...request.headers, 'x-sig': 'abc' },
    });
    p.add(
      apiFile('Orders')
        .beforeRequest(sign)
        .apis(
          api('create')
            .post('/orders')
            .afterResponse(() => undefined),
        ),
      'services/orders/orders.vc.ts',
    );
    const text = [...p.files().values()][0] ?? '';
    expect(text).toContain('beforeRequest:\n  - script: callback:cb1\n');
    expect(text).toContain('afterResponse:\n      - script: callback:cb2\n');
  });

  it('answers a throw with its message, and tells onCallbackError the stack and the call site', async () => {
    const seen: { error: unknown; line: number }[] = [];
    await using p = fake('callback', {
      onCallbackError: (error, callback) => seen.push({ error, line: callback.site.line }),
    });
    p.add(
      testFile('Inline').tests(
        test('checks').steps(
          call('orders#create').expect(
            custom(() => {
              // SITE:throws
              throw new Error('total is wrong');
            }),
          ),
        ),
      ),
      ORDERS,
    );
    const [answer] = (await answers(p)) as {
      error: { code: number; message: string; data: { stack: string } };
    }[];
    expect(answer?.error).toMatchObject({ code: -32000, message: 'total is wrong' });
    expect(answer?.error.data.stack).toContain(HERE);
    expect(seen).toHaveLength(1);
    expect(seen[0]?.error).toMatchObject({ message: 'total is wrong' });
    expect(seen[0]?.line).toBe(lineOf(HERE, '// SITE:' + 'throws') - 1);
  });

  it('refuses a value that is not JSON, and a callback the project does not have', async () => {
    await using p = fake('callback');
    p.add(testFile('Inline').tests(test('big').steps(fn(() => ({ n: 10n }) as never))), ORDERS);
    expect(await answers(p)).toEqual([
      {
        error: expect.objectContaining({
          code: -32000,
          message: expect.stringMatching(/bigint at n, which is not JSON/),
        }),
      },
    ]);
    await using empty = fake('callback');
    expect(await answers(empty)).toEqual([
      {
        error: expect.objectContaining({ message: 'this project has no inline callback missing' }),
      },
    ]);
  });

  it('aborts a callback vc gives up on, and never answers it late', async () => {
    const log = join(mkdtempSync(join(tmpdir(), 'vc-log-')), 'log');
    await using p = fake('callback', { env: { FAKE_VC_LOG_FILE: log } });
    let reason: unknown = 'not aborted';
    p.add(
      testFile('Inline').tests(
        test('hangs').steps(
          fn((_, { signal }) => {
            signal.addEventListener('abort', () => (reason = signal.reason));
            return new Promise((resolve) => setTimeout(() => resolve({}), 80));
          }),
        ),
      ),
      ORDERS,
    );
    expect(await answers(p, 'timeout')).toEqual([{ cancelled: 'cb1' }]);
    expect(reason).toMatchObject({ name: 'AbortError' });
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(logged(log).filter((entry) => 'late' in (entry as object))).toEqual([]);
  });

  it('numbers callbacks per project, the same function keeping its ID', () => {
    const shared = () => ({});
    const file = testFile('Inline').tests(
      test('a').steps(
        fn(() => ({})),
        fn(shared),
      ),
    );
    const one = project({ root: '.' }).add(file, ORDERS);
    const two = project({ root: '.' })
      .add(testFile('Other').tests(test('b').steps(fn(shared))), 'services/orders/other.vc.ts')
      .add(file, ORDERS);
    const ids = (p: ReturnType<typeof project>, path: string) =>
      (p.files().get(path) ?? '').match(/callback:cb\d/g);
    expect(ids(one, '.vibranium/build/ts/services/orders/inline.test.yaml')).toEqual([
      'callback:cb1',
      'callback:cb2',
    ]);
    expect(ids(two, '.vibranium/build/ts/services/orders/other.test.yaml')).toEqual([
      'callback:cb1',
    ]);
    expect(ids(two, '.vibranium/build/ts/services/orders/inline.test.yaml')).toEqual([
      'callback:cb2',
      'callback:cb1',
    ]);
  });
});

describe('project', () => {
  it('maps a diagnostic back to the builder call, with its code, help and fix', async () => {
    await using p = fake();
    p.add(broken(), 'services/users/broken.vc.ts');
    const [error, warning] = [...(await p.check())];
    expect(error).toMatchObject({
      code: 'V2001',
      severity: 'error',
      message: 'unknown api BROKEN',
      text: 'no api has this ID',
      at: { file: '.vibranium/build/ts/services/users/broken.test.yaml' },
      site: { file: HERE, line: lineOf(HERE, 'SITE:' + 'broken') },
      notes: ['IDs are case-sensitive'],
      help: ['call an api that exists'],
      fixes: [{ title: 'use users#get', certain: true }],
      secondary: [
        {
          at: { file: 'services/users/users.api.yaml', line: 4, column: 3 },
          text: 'apis are here',
        },
      ],
    });
    expect(error?.secondary[0]?.site).toBeUndefined();
    expect(warning).toBeUndefined();
  });

  it('throws a CompileError before running a project with errors', async () => {
    await using p = fake();
    p.add(broken(), 'services/users/broken.vc.ts');
    const error = await p.run().catch((e: unknown) => e);
    expect(error).toBeInstanceOf(CompileError);
    expect((error as CompileError).diagnostics).toHaveLength(1);
    const line = lineOf(HERE, 'SITE:' + 'broken');
    expect((error as Error).message).toBe(
      [
        'the project has 1 error:',
        'error[V2001]: unknown api BROKEN',
        `  --> test/project.test.ts:${line}:8`,
        '  (in .vibranium/build/ts/services/users/broken.test.yaml:5:11)',
        '   = no api has this ID',
        '   = services/users/users.api.yaml:4:3: apis are here',
        '   = note: IDs are case-sensitive',
        '   = help: call an api that exists',
        '   = fix: use users#get',
      ].join('\n'),
    );
    await expect(p.export()).rejects.toBeInstanceOf(CompileError);
  });

  it('runs and exports when only a check finding is an error, and gives that error', async () => {
    await using p = fake();
    const file = testFile('CHECKONLY'); // SITE:checkonly
    p.add(file.tests(test('ok').call('users#get')), 'services/users/checkonly.vc.ts');
    const site = { file: HERE, line: lineOf(HERE, 'SITE:' + 'checkonly') };
    const result = await p.run();
    expect(result.status).toBe('passed');
    expect(result.diagnostics).toMatchObject([{ code: 'V2003', severity: 'error', site }]);
    const exported = await p.export();
    expect(exported.files).toEqual({ 'services/x.test.yaml': 'program p2\n' });
    expect(exported.diagnostics).toMatchObject([{ code: 'V2003', severity: 'error', site }]);
    expect((await p.check()).map((d) => d.code)).toEqual(['V2003']);
  });

  it('keeps warnings and still runs', async () => {
    await using p = fake();
    p.add(testFile('WARN').tests(test('ok').call('users#get')), 'services/users/warn.vc.ts');
    const result = await p.run();
    expect(result.status).toBe('passed');
    expect(result.diagnostics.map((d) => [d.code, d.severity])).toEqual([['V4001', 'warning']]);
  });

  it('runs the compiled program with the request the options describe, and streams events', async () => {
    await using p = fake();
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const handle = p.run({
      select: ['users.ok#ok', 'fails'],
      tags: ['smoke'],
      seed: 7n,
      record: false,
      repeat: 2,
      profile: 'ci',
      sets: { a: 1 },
    });
    const events: RunEvent[] = [];
    for await (const event of handle.events()) events.push(event);
    const result = await handle;
    expect(events.map((e) => [e.type, e.seq])).toEqual([
      ['warned', 1],
      ['runFinished', 3],
      ['report', 4],
    ]);
    const sent = JSON.parse(echoed(events[0])) as Record<string, unknown>;
    expect(sent).toEqual({
      handle: 'sdk-1',
      selection: {
        ids: ['users.ok#ok', 'fails'],
        tags: ['smoke'],
        paths: [],
        includeSkipped: false,
      },
      profiles: ['ci'],
      sets: ['a=1'],
      repeat: 2,
      seed: '7',
      bail: false,
      failed: false,
      noCache: false,
      record: false,
      strict: false,
      reports: [],
      program: 'p1',
    });
    expect(result).toMatchObject({ status: 'failed', ok: false, totals: { passed: 2, failed: 0 } });
    const again: RunEvent[] = [];
    for await (const event of handle.events()) again.push(event);
    expect(again).toEqual(events);
  });

  it('keeps each summary a run reduced and counts the failed ones', async () => {
    await using p = fake();
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const result = await p.run({ select: 'summarised' });
    expect(result).toMatchObject({ ok: false, totals: { passed: 2, summariesFailed: 1 } });
    expect(result.summaries.map((summary) => summary.test)).toEqual(['a.b#summarised']);
    const passRate = { label: 'fits', reducer: 'passRate' };
    expect(summaryStat(result.summaries[0] ?? {}, passRate)?.value).toBe(0.5);
  });

  it('keeps each conversation a run reported, read by its action', async () => {
    await using p = fake();
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const result = await p.run({ select: 'looped' });
    expect(result.conversations.map((talk) => talk.owner?.label)).toEqual(['a.b#asks']);
    const transcript = transcriptOf(result.conversations, { action: 'chat' });
    expect(transcript?.stopped).toBe('answered');
    expect(transcript && toolNames(transcript)).toEqual(['lookupOrder']);
    expect(
      transcriptOf(result.conversations, { action: 'chat', owner: 'a.b#other' }),
    ).toBeUndefined();
  });

  it('gives each run a handle of its own', async () => {
    await using p = fake();
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const handles = new Set<unknown>();
    for (const handle of [p.run(), p.run(), p.run()]) {
      await handle;
      for await (const event of handle.events()) {
        if (event.type === 'warned')
          handles.add(JSON.parse(event.data.warning?.message ?? '').handle);
      }
    }
    expect([...handles]).toEqual(['sdk-1', 'sdk-2', 'sdk-3']);
  });

  it('cancels a run when its signal aborts, and events() ends with the same error', async () => {
    const log = join(mkdtempSync(join(tmpdir(), 'vc-sdk-log-')), 'log');
    await using p = fake('', { env: { FAKE_VC_LOG_FILE: log } });
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const controller = new AbortController();
    const handle = p.run({ select: 'hang', signal: controller.signal });
    const events = handle.events()[Symbol.asyncIterator]();
    expect((await events.next()).value).toMatchObject({ type: 'warned' });
    controller.abort();
    const error = await handle.catch((e: unknown) => e);
    expect(error).toMatchObject({ name: 'AbortError' });
    await expect(events.next()).rejects.toBe(error);
    await vi.waitFor(() => expect(logged(log)).toContainEqual({ finished: 'sdk-1' }));
    expect(logged(log).slice(0, 2)).toEqual([
      { ran: 'sdk-1' },
      { cancel: { run: 'sdk-1', level: 'CANCEL_LEVEL_STOP' } },
    ]);
    await expect(p.run()).resolves.toMatchObject({ ok: true });
  });

  it('cancels a run whose event it cannot read, and releases its program once the run ends', async () => {
    const log = join(mkdtempSync(join(tmpdir(), 'vc-sdk-log-')), 'log');
    await using p = fake('', { env: { FAKE_VC_LOG_FILE: log } });
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    await expect(p.run({ select: ['malformed', 'hang'] })).rejects.toThrow(/RunResponse/);
    expect(logged(log)).toEqual([
      { ran: 'sdk-1' },
      { cancel: { run: 'sdk-1', level: 'CANCEL_LEVEL_STOP' } },
      { finished: 'sdk-1' },
      { released: expect.any(String) },
    ]);
  });

  it.each([
    ['not_found', 0],
    ['internal', 1],
  ])(
    'warns of a cancel refused with %s only when the run may still be going',
    async (code, warnings) => {
      const emitWarning = vi.spyOn(process, 'emitWarning').mockImplementation(() => undefined);
      try {
        await using p = fake('', { env: { FAKE_VC_CANCEL_ERROR: code } });
        const controller = new AbortController();
        const handle = p.run({ select: 'hang', signal: controller.signal });
        await handle.events()[Symbol.asyncIterator]().next();
        controller.abort();
        await expect(handle).rejects.toMatchObject({ name: 'AbortError' });
        await p.listRuns();
        expect(emitWarning).toHaveBeenCalledTimes(warnings);
        if (warnings)
          expect(String(emitWarning.mock.calls[0]?.[0])).toMatch(/sdk-1.*cancel refused: internal/);
      } finally {
        emitWarning.mockRestore();
      }
    },
  );

  it('stays quiet when the cancel finds the sidecar gone, as its runs went with it', async () => {
    const emitWarning = vi.spyOn(process, 'emitWarning').mockImplementation(() => undefined);
    try {
      await using p = fake('', { env: { FAKE_VC_CANCEL_ERROR: 'exit' } });
      const controller = new AbortController();
      const handle = p.run({ select: 'hang', signal: controller.signal });
      await handle.events()[Symbol.asyncIterator]().next();
      controller.abort();
      await expect(handle).rejects.toMatchObject({ name: 'AbortError' });
      await expect(p.listRuns()).rejects.toThrow();
      expect(emitWarning).not.toHaveBeenCalled();
    } finally {
      emitWarning.mockRestore();
    }
  });

  it('never sends a run that aborts while it waits for a call slot', async () => {
    const log = join(mkdtempSync(join(tmpdir(), 'vc-sdk-log-')), 'log');
    await using p = fake('', { env: { FAKE_VC_LOG_FILE: log } });
    const controllers = Array.from({ length: 64 }, () => new AbortController());
    const holding = controllers.map((c) => p.run({ select: 'hang', signal: c.signal }));
    for (const run of holding) run.catch(() => undefined);
    await vi.waitFor(() => expect(logged(log)).toContainEqual({ ran: 'sdk-64' }));
    const queued = new AbortController();
    const late = p.run({ select: 'hang', signal: queued.signal });
    await new Promise((resolve) => setTimeout(resolve, 20));
    queued.abort();
    await expect(late).rejects.toMatchObject({ name: 'AbortError' });
    controllers[0]?.abort();
    await vi.waitFor(() => expect(logged(log)).toContainEqual({ finished: 'sdk-1' }));
    await new Promise((resolve) => setTimeout(resolve, 50));
    const entries = logged(log);
    expect(entries).not.toContainEqual({ ran: 'sdk-65' });
    expect(entries).not.toContainEqual({ cancel: { run: 'sdk-65', level: 'CANCEL_LEVEL_STOP' } });
    for (const c of controllers) c.abort();
    await Promise.allSettled(holding);
  });

  it('rejects with the reason the signal was aborted with', async () => {
    await using p = fake();
    const controller = new AbortController();
    const handle = p.run({ select: 'hang', signal: controller.signal });
    await handle.events()[Symbol.asyncIterator]().next();
    const reason = new Error('the user pressed stop');
    controller.abort(reason);
    await expect(handle).rejects.toBe(reason);
  });

  it('rejects a run whose signal has already aborted, before the sidecar starts', async () => {
    await using p = fake();
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const handle = p.run({ signal: AbortSignal.abort() });
    const error = await handle.catch((e: unknown) => e);
    expect(error).toMatchObject({ name: 'AbortError' });
    await expect(handle.events()[Symbol.asyncIterator]().next()).rejects.toBe(error);
    expect(p.vcVersion).toBeUndefined();
  });

  it('checks the files on disk unpinned, with no release that could drop the sidecar', async () => {
    const pidFile = join(mkdtempSync(join(tmpdir(), 'vc-sdk-pid-')), 'pid');
    await using p = fake('norelease', { env: { FAKE_VC_PID_FILE: pidFile } });
    await expect(p.check()).resolves.toEqual([]);
    const pid = readFileSync(pidFile, 'utf8');
    await expect(p.check()).resolves.toEqual([]);
    await expect(p.listRuns()).resolves.toEqual({ runs: [] });
    expect(readFileSync(pidFile, 'utf8')).toBe(pid);
  });

  it('survives a second error from the sidecar process or its stderr', async () => {
    const env = { ...process.env, VIBRANIUM_BIN: FAKE, FAKE_VC_MODE: '' };
    const { client, child } = await startSidecar({ root: tmpdir(), env });
    expect(() => {
      child.emit('error', new Error('first'));
      child.emit('error', new Error('second'));
      child.stderr?.emit('error', new Error('stderr broke'));
    }).not.toThrow();
    await client.close();
  });

  it('refuses failed once builder files are added, before the sidecar starts', async () => {
    await using p = fake();
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const handle = p.run({ failed: true });
    const error = await handle.catch((e: unknown) => e);
    expect(error).toBeInstanceOf(OptionError);
    expect(error).toMatchObject({ name: 'OptionError', option: 'failed' });
    expect(String(error)).toMatch(/rerun failures with `select`/);
    await expect(handle.events()[Symbol.asyncIterator]().next()).rejects.toBe(error);
    expect(p.vcVersion).toBeUndefined();
  });

  it('runs failed on the files on disk when no builder file is added', async () => {
    await using p = fake();
    const handle = p.run({ failed: true });
    await expect(handle).resolves.toMatchObject({ ok: true });
    const first: RunEvent[] = [];
    for await (const event of handle.events()) first.push(event);
    const sent = JSON.parse(
      first[0]?.type === 'warned' ? (first[0].data.warning?.message ?? '') : '',
    );
    expect(sent).toMatchObject({ failed: true });
    expect(sent).not.toHaveProperty('program');
  });

  it('skips a run notification with no event, and the run goes on', async () => {
    await using p = fake();
    const handle = p.run({ select: 'empty' });
    await expect(handle).resolves.toMatchObject({ status: 'passed', ok: true });
    const seen: string[] = [];
    for await (const event of handle.events()) seen.push(event.type);
    expect(seen).toEqual(['warned', 'runFinished', 'report']);
  });

  it('fails the run on a malformed event, without an uncaught exception', async () => {
    await using p = fake();
    await expect(p.run({ select: 'malformed' })).rejects.toThrow(
      /malformed vibranium.engine.v1.RunResponse/,
    );
  });

  it('runs the files on disk with no program when nothing is added', async () => {
    await using p = fake();
    const result = await p.run({ tags: ['smoke'] });
    expect(result).toMatchObject({ status: 'passed', ok: true, diagnostics: [] });
  });

  it('runs at once on programs of their own, each pinned until it ends', async () => {
    await using p = fake('', { env: { FAKE_VC_RUN_DELAY_MS: '20' } });
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const [a, b] = await Promise.all([p.run({ tags: ['a'] }), p.run({ tags: ['b'] })]);
    expect([a.status, b.status]).toEqual(['passed', 'passed']);
  });

  it('waits for a free pin past the 64 programs a session may pin', async () => {
    await using p = fake('', { env: { FAKE_VC_RUN_DELAY_MS: '20' } });
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    const runs = Array.from({ length: 70 }, () => p.run());
    expect((await Promise.all(runs)).every((run) => run.ok)).toBe(true);
  });

  it('releases its program on every path, failures included', async () => {
    await using p = fake();
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    for (let round = 0; round < 70; round += 1) {
      await expect(p.run({ select: 'rejects' })).rejects.toThrow(EngineError);
      await p.check();
      await p.export();
    }
    await expect(p.run()).resolves.toMatchObject({ ok: true });
  });

  it('exports the compiled files', async () => {
    await using p = fake();
    p.add(testFile('Ok').tests(test('ok').call('users#get')), 'services/users/ok.vc.ts');
    expect(await p.export()).toEqual({
      files: { 'services/x.test.yaml': 'program p1\n' },
      diagnostics: [],
      runnerOnly: [],
    });
  });

  it('calls an api and takes the status and body from its response', async () => {
    await using p = fake();
    const result = await p.call(
      'users#create',
      { name: 'Ada', age: 36 },
      { keep: true, profile: ['ci'] },
    );
    expect(result).toMatchObject({
      exit: 0,
      ok: true,
      status: 201,
      body: { id: 'u1' },
      saved: [{ name: 'userId', from: 'users#create', value: 'u1' }],
      notices: ['a notice'],
    });
    expect(result.text).toContain('"vars":["name=Ada","age=36"],"keep":true,"profiles":["ci"]');
    const failed = await p.call('users#fails');
    expect(failed.ok).toBe(false);
    expect(failed).not.toHaveProperty('body');
    expect(failed).not.toHaveProperty('status');
  });

  it('asks for a source path when it cannot tell which module built a file', () => {
    const p = fake();
    const build = runInThisContext('(make) => make("Repl")', { filename: 'REPL1' }) as (
      make: typeof testFile,
    ) => ReturnType<typeof testFile>;
    const file = build(testFile);
    expect(() => p.add(file)).toThrow(
      /could not tell which module built this file .*: pass its path with add\(file, source\)/,
    );
    p.add(file, 'services/repl.vc.ts');
    expect([...p.files().keys()]).toEqual(['.vibranium/build/ts/services/repl.test.yaml']);
  });

  it('refuses two files from one source path, and keeps paths in the project', () => {
    const p = fake();
    p.add(broken(), 'services/a.vc.ts');
    expect(() => p.add(broken(), 'services/a.vc.ts')).toThrow(
      /two test files map to .*services\/a.test.yaml: services\/a.vc.ts and services\/a.vc.ts/,
    );
    expect(() => p.add(broken(), 'services/a.test.ts')).toThrow(
      /two test files map to .*services\/a.test.yaml: services\/a.vc.ts and services\/a.test.ts/,
    );
    expect(() => p.add(broken(), './services/../services/a.vc.ts')).toThrow(/two test files/);
    expect(() => p.add(broken(), '.\\services\\a.vc.ts')).toThrow(/two test files/);
    expect(() => p.add(broken())).toThrow(/not inside the project/);
    expect([...p.files().keys()]).toEqual(['.vibranium/build/ts/services/a.test.yaml']);
  });
});
