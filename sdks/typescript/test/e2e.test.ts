/**
 * Against a real `vc`: set VC_E2E=1 and VIBRANIUM_BIN to a vc binary. The run and call tests also
 * need the demo server on port 7421; they start it with `vc demo start --detach` when it is not
 * up, and stop it after.
 */
import { execFile } from 'node:child_process';
import { appendFileSync, cpSync, mkdtempSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import {
  api,
  apiFile,
  call,
  custom,
  fn,
  project,
  status,
  test,
  testFile,
  type RunEvent,
} from '../src/index.js';
import { lineOf } from './helpers.js';

const HERE = fileURLToPath(import.meta.url);
const EXAMPLES = fileURLToPath(new URL('../../../site/src/examples/', import.meta.url));
const DEMO = 'http://localhost:7421';
const run = promisify(execFile);

/** A scratch copy of the site examples, so `vc` never writes into site/src/examples. */
function scratch(): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-sdk-e2e-')));
  cpSync(EXAMPLES, root, { recursive: true });
  return root;
}

const up = (): Promise<boolean> =>
  fetch(DEMO, { signal: AbortSignal.timeout(1000) }).then(
    () => true,
    () => false,
  );

describe.skipIf(!process.env['VC_E2E'])('against vc', () => {
  const bin = process.env['VIBRANIUM_BIN'] ?? '';
  let started = false;

  beforeAll(async () => {
    if (await up()) return;
    await run(bin, ['demo', 'start', '--detach']);
    started = true;
  }, 30_000);

  afterAll(async () => {
    if (started) await run(bin, ['demo', 'stop']);
  });

  it('speaks the same contract major', async () => {
    await using p = project({ root: scratch() });
    await p.listRuns();
    expect(p.vcVersion).toMatch(/^\d+\.\d+\.\d+/);
  });

  it('checks the examples with no errors', async () => {
    await using p = project({ root: scratch() });
    const errors = (await p.check()).filter((d) => d.severity === 'error');
    expect(errors).toEqual([]);
  });

  it('runs a test written in code beside the YAML ones', async () => {
    await using p = project({ root: scratch() });
    p.add(
      testFile('Users from code').tests(
        test('listsUsersFromCode').call('users#list').expect(status(200)),
      ),
      'services/users/fromcode.vc.ts',
    );
    const handle = p.run({ select: 'users.fromcode', record: false });
    const events: RunEvent[] = [];
    for await (const event of handle.events()) events.push(event);
    const result = await handle;
    expect(result).toMatchObject({ status: 'passed', ok: true, totals: { passed: 1, failed: 0 } });
    expect(events.filter((e) => e.type === 'testFinished')).toHaveLength(1);
    expect(events.at(-2)?.type).toBe('runFinished');
    expect(events.at(-1)?.type).toBe('report');
  });

  it('cancels a run on a slow route when its signal aborts, and the session goes on', async () => {
    await using p = project({ root: scratch() });
    p.add(
      apiFile('Slow').baseUrl('${var.usersUrl}').apis(api('wait').get('/slow?ms=10000')),
      'services/slow/slow.vc.ts',
    );
    p.add(
      testFile('Slow').tests(test('waitsLong').call('slow#wait').expect(status(200))),
      'services/slow/waits.vc.ts',
    );
    const controller = new AbortController();
    const handle = p.run({ select: 'slow.waits', record: false, signal: controller.signal });
    for await (const event of handle.events()) {
      if (event.type === 'actionStarted') break;
    }
    controller.abort();
    await expect(handle).rejects.toMatchObject({ name: 'AbortError' });
    expect((await p.check()).filter((d) => d.severity === 'error')).toEqual([]);
    // vc sdk serve exits once its calls end, so a run the cancel did not stop holds the close
    // until the SDK kills the sidecar 5 s on.
    const closing = Date.now();
    await p[Symbol.asyncDispose]();
    expect(Date.now() - closing).toBeLessThan(3000);
  }, 20_000);

  it('runs inline functions in this process: a function action and custom checks', async () => {
    const seen: unknown[] = [];
    await using p = project({ root: scratch() });
    p.add(
      testFile('Inline from code').tests(
        test('runsInlineFunctions').steps(
          fn(async ({ vars }) => {
            seen.push(vars['nope'] ?? 'no var');
            return { picked: 'users#list' };
          }),
          call('users#list').expect(
            status(200),
            custom(({ response }) => (seen.push(response.status), response.status === 200)),
          ),
        ),
        test('failsInlineCheck')
          .call('users#list')
          .expect(custom(() => 'not today')),
      ),
      'services/users/inline.vc.ts',
    );
    const result = await p.run({ select: 'users.inline', record: false });
    expect(result.totals).toMatchObject({ passed: 1, failed: 1 });
    expect(seen).toEqual(['no var', 200]);
  });

  it('reports a callback that throws, and V5116 past the wait, with the signal aborted', async () => {
    let aborted = false;
    const errors: unknown[] = [];
    await using p = project({ root: scratch(), onCallbackError: (error) => errors.push(error) });
    p.add(
      testFile('Inline failures').tests(
        test('throwsInline').steps(
          fn(() => {
            throw new Error('seeding failed');
          }),
        ),
        test('waitsTooLong').steps(
          fn(
            (_, { signal }) =>
              new Promise((resolve) => {
                signal.addEventListener('abort', () => ((aborted = true), resolve({})));
              }),
          ).timeout('200ms'),
        ),
      ),
      'services/users/inlinefail.vc.ts',
    );
    const handle = p.run({ select: 'users.inlinefail', record: false });
    const events: RunEvent[] = [];
    for await (const event of handle.events()) events.push(event);
    expect((await handle).totals).toMatchObject({ failed: 2 });
    const text = JSON.stringify(events.filter((e) => e.type === 'testFinished'));
    expect(text).toContain('seeding failed');
    expect(text).toContain('V5116');
    expect(aborted).toBe(true);
    expect(errors).toMatchObject([{ message: 'seeding failed' }]);
  });

  it('runs two at once in one session, each on its own program', async () => {
    await using p = project({ root: scratch() });
    p.add(
      testFile('Users from code').tests(
        test('listsUsersFromCode').call('users#list').expect(status(200)),
      ),
      'services/users/fromcode.vc.ts',
    );
    const [a, b] = await Promise.all([
      p.run({ select: 'users.fromcode', record: false }),
      p.run({ tags: ['smoke'], record: false }),
    ]);
    expect(a).toMatchObject({ ok: true, totals: { passed: 1 } });
    expect(b.ok).toBe(true);
    expect((await p.check()).filter((d) => d.severity === 'error')).toEqual([]);
  });

  it('still runs and exports when a schedule names a missing test, and gives its V2003', async () => {
    const root = scratch();
    appendFileSync(
      join(root, 'vibranium.config.yaml'),
      '\nschedules:\n  - id: nightly\n    cron: "0 2 * * *"\n    selectors: users.crud#nope\n',
    );
    await using p = project({ root });
    p.add(
      testFile('Users from code').tests(
        test('listsUsersFromCode').call('users#list').expect(status(200)),
      ),
      'services/users/fromcode.vc.ts',
    );
    const result = await p.run({ select: 'users.fromcode', record: false });
    expect(result).toMatchObject({ ok: true, totals: { passed: 1 } });
    const at = expect.objectContaining({ file: 'vibranium.config.yaml' }) as unknown;
    const v2003 = { code: 'V2003', severity: 'error', at };
    expect(result.diagnostics).toContainEqual(expect.objectContaining(v2003));
    const exported = await p.export();
    expect(Object.keys(exported.files)).not.toEqual([]);
    expect(exported.diagnostics).toContainEqual(expect.objectContaining(v2003));
  });

  it('runs the YAML tests by tag', async () => {
    await using p = project({ root: scratch() });
    const result = await p.run({ tags: ['smoke'], record: false });
    expect(result.ok).toBe(true);
    expect(result.totals.passed).toBeGreaterThan(0);
  });

  it('calls an api from the files on disk', async () => {
    await using p = project({ root: scratch() });
    const result = await p.call('users#list');
    expect(result).toMatchObject({ ok: true, status: 200 });
    expect(Array.isArray(result.body)).toBe(true);
  });

  it('maps a broken reference to the builder call that made it', async () => {
    await using p = project({ root: scratch() });
    p.add(
      testFile('Broken').tests(
        test('callsNothing').call('users#nope'), // E2E:nope
      ),
      'services/users/broken.vc.ts',
    );
    const found = (await p.check()).find((d) => d.at?.file.startsWith('.vibranium/build/ts/'));
    expect(found).toMatchObject({
      severity: 'error',
      site: { file: HERE, line: lineOf(HERE, 'E2E:' + 'nope') },
    });
    expect(found?.code).toMatch(/^V2/);
  });

  it('gives V2001 when a code file has the ID of a YAML file, at the builder call', async () => {
    await using p = project({ root: scratch() });
    const file = testFile('Collides'); // E2E:collides
    p.add(file.tests(test('collides').call('users#list')), 'services/users/crud.vc.ts');
    const collision = (await p.check()).find((d) => d.code === 'V2001');
    expect(collision?.message).toBe('two files have the ID `users.crud`');
    const labels = [{ at: collision?.at, site: collision?.site }, ...(collision?.secondary ?? [])];
    const ours = labels.find(
      (label) => label.at?.file === '.vibranium/build/ts/services/users/crud.test.yaml',
    );
    expect(ours?.site).toMatchObject({ file: HERE, line: lineOf(HERE, 'E2E:' + 'collides') });
    expect(labels.some((label) => label.at?.file === 'services/users/crud.test.yaml')).toBe(true);
    expect(collision?.help).toEqual(['rename or move one of the files']);
  });
});
