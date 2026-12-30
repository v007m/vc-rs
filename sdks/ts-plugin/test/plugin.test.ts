import {
  mkdirSync,
  mkdtempSync,
  realpathSync,
  renameSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import ts from 'typescript';
import { describe, expect, it, vi } from 'vitest';
import init from '../src/index.js';
import { decorate } from '../src/plugin.js';
import {
  type AnswerFix,
  Paths,
  inside,
  quoted,
  rebased,
  shownByFile,
} from '../src/worker/index.js';
import { answered, fakeChild, harness, scratchRoot, siteOf, world } from './harness.js';

const DECLARE = `declare function testFile(name: string): { tests(...tests: unknown[]): unknown };
declare function test(id: string): {
  call(id: string, ...rest: unknown[]): { expect(...checks: unknown[]): unknown };
};
`;

const CRUD = `${DECLARE}
export const crud = testFile('Users CRUD').tests(
  test('getsUser').call('BROKEN'),
  test('failsLogin').call(
    'users#login',
  ),
);
`;

const HELPER = `${DECLARE}
export const shared = () => test('shared').call('BROKEN');
`;

const settle = async (child: ReturnType<typeof fakeChild>, runs: number) =>
  vi.waitFor(() => expect(child.runs).toHaveLength(runs));

describe('the tsserver plugin', () => {
  it('shows a diagnostic at the builder call, from its name to the end of its arguments', async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const h = harness(
      root,
      { 'a.vc.ts': CRUD, 'closed.vc.ts': CRUD },
      { ...child, open: ['a.vc.ts'] },
    );
    expect(h.vc('a.vc.ts')).toEqual([]);
    await settle(child, 1);
    expect(Object.keys(child.runs[0]?.request.buffers ?? {})).toEqual(['a.vc.ts']);
    expect(child.runs[0]?.request).toMatchObject({ root, timeoutMs: 10_000 });

    const file = join(root, 'a.vc.ts');
    child.runs[0]?.answer([
      answered(siteOf(file, CRUD, ".call('BROKEN')", 1), {
        secondary: [
          {
            text: 'apis are here',
            at: { file: 'services/users/users.api.yaml', line: 4, column: 3 },
          },
        ],
        help: ['call an api that exists'],
        notes: ['IDs are case-sensitive'],
      }),
    ]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    const [shown] = h.vc('a.vc.ts');
    expect(shown).toMatchObject({
      start: CRUD.indexOf("call('BROKEN')"),
      length: "call('BROKEN')".length,
      code: 902001,
      category: ts.DiagnosticCategory.Error,
      source: 'vc',
      messageText: [
        'V2001 unknown api BROKEN',
        'no api has this ID',
        'apis are here (in services/users/users.api.yaml:4:3)',
        'help: call an api that exists',
        'note: IDs are case-sensitive',
      ].join('\n'),
    });
    expect(h.vc('closed.vc.ts')).toEqual([]);
  });

  it("covers only the name of a call over lines, and shows a helper module's own", async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD, 'helper.ts': HELPER }, child);
    h.vc('a.vc.ts');
    await settle(child, 1);
    const [a, helper] = [join(root, 'a.vc.ts'), join(root, 'helper.ts')];
    child.runs[0]?.answer([
      answered(siteOf(a, CRUD, '.call(\n', 1), { code: 'V2002', severity: 'warning' }),
      answered(siteOf(helper, HELPER, ".call('BROKEN')", 1), { code: 'load', severity: 'info' }),
      answered(undefined, { code: 'V1001' }),
    ]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    expect(h.vc('a.vc.ts')).toMatchObject([
      {
        start: 0,
        length: 0,
        messageText: expect.stringMatching(/^vc diagnostics: nothing compiled/),
      },
      {
        start: CRUD.indexOf('call(\n'),
        length: 4,
        code: 902002,
        category: ts.DiagnosticCategory.Warning,
      },
    ]);
    expect(h.vc('helper.ts')).toMatchObject([
      {
        start: HELPER.indexOf("call('BROKEN')"),
        code: 900000,
        category: ts.DiagnosticCategory.Message,
        messageText: 'unknown api BROKEN\nno api has this ID',
      },
    ]);
  });

  it('gives secondary labels in code files as related information', async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD, 'helper.ts': HELPER }, child);
    h.vc('a.vc.ts');
    await settle(child, 1);
    const [a, helper] = [join(root, 'a.vc.ts'), join(root, 'helper.ts')];
    const label = { text: 'defined here', site: siteOf(helper, HELPER, "test('shared')") };
    child.runs[0]?.answer([
      answered(siteOf(a, CRUD, ".call('BROKEN')", 1), { secondary: [label] }),
    ]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    const [shown] = h.vc('a.vc.ts');
    expect(shown?.relatedInformation).toMatchObject([
      {
        start: HELPER.indexOf("test('shared')"),
        length: "test('shared')".length,
        messageText: 'defined here',
        code: 902001,
      },
    ]);
    expect(shown?.relatedInformation?.[0]?.file?.fileName).toBe(helper);
  });

  it('runs one child at a time, the waiting check sending the latest text', async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD }, child);
    h.vc('a.vc.ts');
    await settle(child, 1);
    h.vc('a.vc.ts');
    h.edit('a.vc.ts', `${CRUD}// two\n`);
    h.vc('a.vc.ts');
    h.edit('a.vc.ts', `${CRUD}// three\n`);
    h.vc('a.vc.ts');
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(child.runs).toHaveLength(1);
    child.runs[0]?.answer([]);
    await settle(child, 2);
    expect(child.runs[1]?.request.buffers['a.vc.ts']).toBe(`${CRUD}// three\n`);
    child.runs[1]?.answer([]);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(child.runs).toHaveLength(2);
  });

  it('skips a check while a code module will not parse, and keeps the last results', async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD }, child);
    h.vc('a.vc.ts');
    await settle(child, 1);
    child.runs[0]?.answer([answered(siteOf(join(root, 'a.vc.ts'), CRUD, "testFile('Users"))]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    h.edit('a.vc.ts', `${CRUD}export const = ;\n`);
    expect(h.vc('a.vc.ts')).toHaveLength(1);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(child.runs).toHaveLength(1);
    expect(h.vc('a.vc.ts')).toHaveLength(1);
  });

  it('clears the results of a failed check and says so on each code module', async () => {
    const root = scratchRoot();
    let calls = 0;
    const run = async (request: { root: string }) => {
      calls += 1;
      return calls === 1
        ? {
            root: request.root,
            diagnostics: [answered(siteOf(join(root, 'a.vc.ts'), CRUD, 'test('))],
          }
        : { root: request.root, error: 'vibranium-sdk diagnose exited 1\nmore' };
    };
    const h = harness(root, { 'a.vc.ts': CRUD, 'helper.ts': HELPER }, { run });
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    expect(h.vc('a.vc.ts')[0]?.code).toBe(902001);
    h.edit('a.vc.ts', `${CRUD}// edited\n`);
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(2));
    expect(h.logs).toContain('[vibranium] vibranium-sdk diagnose exited 1\nmore');
    expect(h.vc('a.vc.ts')).toMatchObject([
      {
        start: 0,
        length: 0,
        code: 900000,
        category: ts.DiagnosticCategory.Message,
        messageText:
          'vc diagnostics failed: vibranium-sdk diagnose exited 1 (more in the TS server log)',
      },
    ]);
    expect(h.vc('helper.ts')).toEqual([]);
  });

  it('lands an answer that cannot be shown as a failed check, never a stale result', async () => {
    const root = scratchRoot();
    const run = async (request: { root: string }) => {
      const full = answered(siteOf(join(root, 'a.vc.ts'), CRUD, 'test('));
      return { root: request.root, diagnostics: [{ ...full, secondary: undefined }] } as never;
    };
    const h = harness(root, { 'a.vc.ts': CRUD }, { run });
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    expect(h.vc('a.vc.ts')).toMatchObject([
      {
        code: 900000,
        category: ts.DiagnosticCategory.Message,
        messageText: expect.stringMatching(
          /^vc diagnostics failed: the answer could not be shown: /,
        ),
      },
    ]);
    expect(h.logs.some((line) => line.includes('the answer could not be shown'))).toBe(true);
  });

  it('says nothing compiled on each open code module when a closed helper throws at load', async () => {
    const root = scratchRoot({ 'helper.ts': "export const h = 1;\nthrow new Error('boom');\n" });
    const load = answered(
      { file: join(root, 'helper.ts'), line: 2, column: 7 },
      { code: 'load', message: 'Error: boom', text: '' },
    );
    const run = async (request: { root: string }) => ({ root: request.root, diagnostics: [load] });
    const h = harness(root, { 'a.vc.ts': CRUD, 'b.vc.ts': CRUD, 'notes.ts': HELPER }, { run });
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    const note = {
      start: 0,
      length: 0,
      code: 900000,
      category: ts.DiagnosticCategory.Message,
      messageText:
        'vc diagnostics: nothing compiled \u2014 helper.ts:2 failed to load: Error: boom',
    };
    expect(h.vc('a.vc.ts')).toMatchObject([note]);
    expect(h.vc('b.vc.ts')).toMatchObject([note]);
    expect(h.vc('notes.ts')).toEqual([]);
  });

  it('takes a load error with no place to show it as a failed check', async () => {
    const root = scratchRoot();
    const lost = answered(undefined, { code: 'load', message: 'Error: EACCES: denied', text: '' });
    const run = async (request: { root: string }) => ({ root: request.root, diagnostics: [lost] });
    const h = harness(root, { 'a.vc.ts': CRUD }, { run });
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    expect(h.vc('a.vc.ts')).toMatchObject([
      {
        code: 900000,
        category: ts.DiagnosticCategory.Message,
        messageText:
          'vc diagnostics failed: nothing compiled: Error: EACCES: denied (more in the TS server log)',
      },
    ]);
  });

  it('wraps the inner service again when tsserver re-creates the plugin on a tsconfig reload', async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD }, child);
    h.vc('a.vc.ts');
    await settle(child, 1);
    child.runs[0]?.answer([answered(siteOf(join(root, 'a.vc.ts'), CRUD, 'test('))]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));

    const reloaded = decorate(ts, { ...h.info, languageService: h.service }, child);
    const file = join(root, 'a.vc.ts');
    const vc = (service: ts.LanguageService) =>
      service.getSemanticDiagnostics(file).filter((item) => item.source === 'vc');
    expect(vc(reloaded).map((item) => item.code)).toEqual([902001]);
    expect(h.world.watches.filter((watch) => !watch.closed)).toHaveLength(1);

    const off = decorate(
      ts,
      { ...h.info, languageService: reloaded, config: { enabled: false } },
      child,
    );
    expect(off).toBe(h.languageService);
    expect(vc(off)).toEqual([]);
    expect(h.world.watches.every((watch) => watch.closed)).toBe(true);
  });

  it('finds the SDK again before each check, so an upgrade is picked up', async () => {
    const root = scratchRoot({ 'node_modules/@v007m/vibranium-sdk/cli2.js': '' });
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD }, child);
    const manifest = join(root, 'node_modules/@v007m/vibranium-sdk/package.json');
    h.vc('a.vc.ts');
    await settle(child, 1);
    expect(child.runs[0]?.request.script).toBe(
      join(root, 'node_modules/@v007m/vibranium-sdk/cli.js'),
    );
    writeFileSync(manifest, '{"bin":{"vibranium-sdk":"./cli2.js"}}');
    child.runs[0]?.answer([]);
    h.edit('a.vc.ts', `${CRUD}// two\n`);
    h.vc('a.vc.ts');
    await settle(child, 2);
    expect(child.runs[1]?.request.script).toBe(
      join(root, 'node_modules/@v007m/vibranium-sdk/cli2.js'),
    );
    writeFileSync(manifest, '{}');
    child.runs[1]?.answer([]);
    h.edit('a.vc.ts', `${CRUD}// three\n`);
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(3));
    expect(String(h.vc('a.vc.ts')[0]?.messageText)).toContain('has no `vibranium-sdk` bin');
  });

  it('shows real-path sites on the files of a root opened through a symlink', async () => {
    const real = scratchRoot();
    const link = join(realpathSync(mkdtempSync(join(tmpdir(), 'vc-ts-plugin-link-'))), 'project');
    symlinkSync(real, link);
    const child = fakeChild();
    const h = harness(link, { 'a.vc.ts': CRUD, 'helper.ts': HELPER }, child);
    h.vc('a.vc.ts');
    await settle(child, 1);
    expect(Object.keys(child.runs[0]?.request.buffers ?? {}).sort()).toEqual([
      'a.vc.ts',
      'helper.ts',
    ]);
    const label = {
      text: 'defined here',
      site: siteOf(join(real, 'helper.ts'), HELPER, "test('shared')"),
    };
    child.runs[0]?.answer([
      answered(siteOf(join(real, 'a.vc.ts'), CRUD, ".call('BROKEN')", 1), { secondary: [label] }),
    ]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    const [shown] = h.vc('a.vc.ts');
    expect(shown?.start).toBe(CRUD.indexOf("call('BROKEN')"));
    expect(shown?.relatedInformation?.[0]?.file?.fileName).toBe(join(link, 'helper.ts'));
  });

  it('takes up a usable Node when a later create brings one, clearing the Node note', async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const old = {
      execPath: '/electron',
      version: 'v20.0.0',
      electron: true,
      path: '',
      windows: false,
      versionOf: () => undefined,
    };
    const h = harness(root, { 'a.vc.ts': CRUD }, { ...child, host: old });
    expect(String(h.vc('a.vc.ts')[0]?.messageText)).toMatch(/need Node 22\.18 or later/);
    expect(h.world.watches).toHaveLength(0);

    const reloaded = decorate(
      ts,
      { ...h.info, languageService: h.service },
      { ...child, quietMs: 0 },
    );
    const file = join(root, 'a.vc.ts');
    const vc = () => reloaded.getSemanticDiagnostics(file).filter((item) => item.source === 'vc');
    expect(vc()).toEqual([]);
    await settle(child, 1);
    child.runs[0]?.answer([answered(siteOf(file, CRUD, 'test('))]);
    await vi.waitFor(() => expect(vc().map((item) => item.code)).toEqual([902001]));
    expect(h.world.watches).toHaveLength(1);
    expect(h.logs.some((line) => line.includes('the last tsconfig loaded wins'))).toBe(true);
  });

  it("applies a later tsconfig's debounce to the root's shared worker", async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const shared = world();
    const api = harness(
      root,
      { 'api/a.vc.ts': CRUD },
      { ...child, world: shared, folder: join(root, 'api') },
    );
    const web = harness(
      root,
      { 'web/b.vc.ts': CRUD },
      { ...child, world: shared, folder: join(root, 'web'), config: { debounce: 400 } },
    );
    web.vc('web/b.vc.ts');
    await new Promise((resolve) => setTimeout(resolve, 150));
    expect(child.runs).toHaveLength(0);
    await settle(child, 1);
    expect(api.logs.some((line) => line.includes('400 ms pause'))).toBe(true);
  });

  it('runs one worker per root for every tsconfig under it, with all their open files', async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const shared = world();
    const api = harness(
      root,
      { 'api/a.vc.ts': CRUD },
      { ...child, world: shared, folder: join(root, 'api') },
    );
    const web = harness(
      root,
      { 'web/b.vc.ts': CRUD },
      { ...child, world: shared, folder: join(root, 'web') },
    );
    api.vc('api/a.vc.ts');
    web.vc('web/b.vc.ts');
    await settle(child, 1);
    expect(Object.keys(child.runs[0]?.request.buffers ?? {}).sort()).toEqual([
      'api/a.vc.ts',
      'web/b.vc.ts',
    ]);
    child.runs[0]?.answer([
      answered(siteOf(join(root, 'api/a.vc.ts'), CRUD, ".call('BROKEN')", 1)),
      answered(siteOf(join(root, 'web/b.vc.ts'), CRUD, ".call('BROKEN')", 1)),
    ]);
    await vi.waitFor(() => expect([api.refreshes(), web.refreshes()]).toEqual([1, 1]));
    expect(api.vc('api/a.vc.ts')).toHaveLength(1);
    expect(web.vc('web/b.vc.ts')).toHaveLength(1);

    api.edit('web/b.vc.ts', `${CRUD}// unsaved in the other project\n`);
    api.vc('api/a.vc.ts');
    web.vc('web/b.vc.ts');
    await settle(child, 2);
    expect(child.runs[1]?.request.buffers['web/b.vc.ts']).toContain('unsaved in the other project');
    expect(child.runs).toHaveLength(2);
  });

  it('stays off with one log line: disabled, no config root, or no SDK', () => {
    const files = { 'a.vc.ts': CRUD };
    const off = harness(scratchRoot(), files, { config: { enabled: false } });
    expect(off.service).toBe(off.languageService);
    expect(off.logs).toEqual(['[vibranium] off in tsconfig']);

    const bare = realpathSync(mkdtempSync(join(tmpdir(), 'vc-ts-plugin-bare-')));
    const noRoot = harness(bare, files);
    expect(noRoot.service).toBe(noRoot.languageService);
    expect(noRoot.logs).toEqual([
      '[vibranium] no vibranium.config.yaml at or above the tsconfig: off',
    ]);
  });

  it('stays on without the SDK, says so, and checks again once it is installed', async () => {
    const root = scratchRoot();
    const sdk = join(root, 'node_modules/@v007m/vibranium-sdk');
    renameSync(sdk, `${sdk}-later`);
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD }, child);
    expect(h.service).not.toBe(h.languageService);
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    expect(child.runs).toHaveLength(0);
    expect(h.vc('a.vc.ts')[0]?.messageText).toBe(
      'vc diagnostics failed: @v007m/vibranium-sdk is not installed (more in the TS server log)',
    );
    renameSync(`${sdk}-later`, sdk);
    const [watch] = h.world.watches;
    watch?.changed(sdk);
    await settle(child, 1);
    child.runs[0]?.answer([]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(2));
    expect(h.vc('a.vc.ts')).toEqual([]);
  });

  it('checks again when an api file, a closed helper or the env schema changes, never for noise', async () => {
    const root = scratchRoot();
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD }, child);
    h.vc('a.vc.ts');
    await settle(child, 1);
    child.runs[0]?.answer([]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    expect(h.world.watches.map(({ path, recursive }) => ({ path, recursive }))).toEqual([
      { path: root, recursive: true },
    ]);
    const [watch] = h.world.watches;
    for (const noise of [
      'node_modules/left-pad/index.js',
      '.git/index',
      '.vibranium/cache/x.json',
      'a.vc.ts',
      'notes.md',
      'types.d.ts',
    ]) {
      watch?.changed(join(root, noise));
    }
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(child.runs).toHaveLength(1);
    const changes = [
      'services/users/users.api.yaml',
      'vibranium.config.yml',
      '.env.schema',
      'lib/helper.ts',
    ];
    for (const [index, change] of changes.entries()) {
      watch?.changed(join(root, change));
      await settle(child, index + 2);
      child.runs[index + 1]?.answer([]);
      await vi.waitFor(() => expect(h.refreshes()).toBe(index + 2));
    }
    h.service.dispose();
    expect(watch?.closed).toBe(true);
  });

  it('never loops on a file a module writes as it loads, yet sees a real change to it later', async () => {
    const root = scratchRoot();
    const seed = join(root, 'fixtures', 'seed.yaml');
    mkdirSync(dirname(seed), { recursive: true });
    const child = fakeChild();
    const h = harness(root, { 'a.vc.ts': CRUD }, { ...child, quietMs: 100 });
    const [watch] = h.world.watches;
    const loads = () => {
      writeFileSync(seed, 'users: [ada]\n');
      watch?.changed(seed);
    };
    h.vc('a.vc.ts');
    await settle(child, 1);
    loads();
    child.runs[0]?.answer([]);
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    loads();
    await new Promise((resolve) => setTimeout(resolve, 200));
    loads();
    watch?.changed(join(root, 'dist', 'bundle.js'));
    watch?.changed(join(root, 'coverage', 'lcov.yaml'));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(child.runs).toHaveLength(1);

    writeFileSync(seed, 'users: [ada, grace]\n');
    watch?.changed(seed);
    await settle(child, 2);
  });

  it('checks again when diagnostics are asked for a while after a failed check', async () => {
    const root = scratchRoot();
    let calls = 0;
    const run = async (request: { root: string }) => {
      calls += 1;
      return calls === 1
        ? { root: request.root, error: 'vc sidecar crashed' }
        : { root: request.root, diagnostics: [] };
    };
    const h = harness(root, { 'a.vc.ts': CRUD }, { run, retryMs: 300 });
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(1));
    h.vc('a.vc.ts');
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(calls).toBe(1);
    await new Promise((resolve) => setTimeout(resolve, 300));
    h.vc('a.vc.ts');
    await vi.waitFor(() => expect(h.refreshes()).toBe(2));
    expect(calls).toBe(2);
    expect(h.vc('a.vc.ts')).toEqual([]);
  });

  it('says Node 22.18 is needed on each code module when no Node fits', () => {
    const host = {
      execPath: '/electron',
      version: 'v20.0.0',
      electron: true,
      path: '',
      windows: false,
      versionOf: () => undefined,
    };
    const h = harness(scratchRoot(), { 'a.vc.ts': CRUD, 'helper.ts': HELPER }, { host });
    expect(h.vc('a.vc.ts')).toMatchObject([
      { start: 0, length: 0, code: 900000, category: ts.DiagnosticCategory.Message },
    ]);
    expect(String(h.vc('a.vc.ts')[0]?.messageText)).toMatch(/need Node 22\.18 or later/);
    expect(h.vc('helper.ts')).toEqual([]);
  });

  it("takes a relative node option from the tsconfig's folder, for the check and the run", async () => {
    const root = scratchRoot({ 'api/tsconfig.json': '{}' });
    const folder = join(root, 'api');
    const node = join(folder, 'bin', 'node');
    expect(process.cwd()).not.toBe(folder);
    const asked: string[] = [];
    const host = {
      execPath: '/electron',
      version: 'v20.0.0',
      electron: true,
      path: '',
      windows: false,
      versionOf: (path: string) => (asked.push(path), path === node ? 'v22.18.0' : undefined),
    };
    const child = fakeChild();
    const h = harness(
      root,
      { 'a.vc.ts': CRUD },
      { ...child, host, folder, config: { debounce: 1, node: 'bin/node' } },
    );
    h.vc('a.vc.ts');
    await settle(child, 1);
    expect(asked).toEqual([node]);
    expect(child.runs[0]?.request.node).toBe(node);
  });

  it('is the factory tsserver calls with its own typescript module', () => {
    const root = scratchRoot();
    const plain = harness(root, { 'a.vc.ts': CRUD }, { config: { enabled: false } });
    const module = init({ typescript: ts });
    const info = {
      languageService: plain.languageService,
      config: { enabled: false },
      project: { projectService: { logger: { info: () => undefined } } },
    } as unknown as ts.server.PluginCreateInfo;
    expect(module.create(info)).toBe(plain.languageService);
  });

  it('moves a landed span past an edit until the next check replaces it', () => {
    const before = 'ab call(x) cd';
    const span = { start: 3, length: 7 };
    expect(rebased(span, before, before)).toEqual(span);
    expect(rebased(span, before, `\n${before}`)).toEqual({ start: 4, length: 7 });
    expect(rebased(span, before, 'ab call(x) cd!')).toEqual(span);
    expect(rebased(span, before, 'ab call(yy) cd')).toEqual({ start: 3, length: 8 });
    expect(rebased(span, before, 'cd')).toEqual({ start: 0, length: 0 });
    expect(rebased({ start: 20, length: 5 }, undefined, 'short')).toEqual({ start: 5, length: 0 });
  });

  it('keys a file the same through a real path, and through any case of a Windows path', () => {
    const posix = new Paths('/work/link', { real: '/private/work/real', windows: false });
    expect(posix.key('/private/work/real/a.vc.ts')).toBe('/work/link/a.vc.ts');
    expect(posix.project('/private/work/real/s/a.vc.ts')).toBe('s/a.vc.ts');
    expect(posix.ours('/work/link/node_modules/x.ts')).toBe(false);
    expect(posix.key('/WORK/link/a.vc.ts')).toBe('/WORK/link/a.vc.ts');

    const windows = new Paths('c:/Proj', { real: 'c:/Proj', windows: true });
    expect(windows.key('C:\\proj\\A.vc.ts')).toBe(windows.key('c:/Proj/a.vc.ts'));
    expect(windows.ours('C:\\PROJ\\a.vc.ts')).toBe(true);
    const text = "test('x').call('BROKEN');\n";
    const landed = shownByFile(
      ts,
      [answered({ file: 'C:\\Proj\\a.vc.ts', line: 1, column: 11 })],
      { paths: windows, buffers: { 'a.vc.ts': text } },
      () => undefined,
    );
    expect([...landed.shown.keys()]).toEqual([windows.key('c:/proj/a.vc.ts')]);
    expect(landed.shown.get('c:/proj/a.vc.ts')?.[0]?.start).toBe(text.indexOf('call'));
  });

  it('sees a project that itself lives under a node_modules folder, but not its own', () => {
    const paths = new Paths('/x/node_modules/proj', {
      real: '/x/node_modules/proj',
      windows: false,
    });
    expect(paths.ours('/x/node_modules/proj/services/a.vc.ts')).toBe(true);
    expect(paths.ours('/x/node_modules/proj/node_modules/dep/index.ts')).toBe(false);
    const windows = new Paths('c:/Node_Modules/Proj', {
      real: 'c:/Node_Modules/Proj',
      windows: true,
    });
    expect(windows.ours('C:\\node_modules\\proj\\a.vc.ts')).toBe(true);
    expect(windows.ours('C:\\node_modules\\proj\\Node_Modules\\x.ts')).toBe(false);
  });

  it('sends a Windows path in its own case, and still reads its buffer back by key', () => {
    const windows = new Paths('c:/Proj', { real: 'C:/Proj', windows: true });
    expect(windows.project('C:\\Proj\\Services\\Users\\Crud.vc.ts')).toBe(
      'Services/Users/Crud.vc.ts',
    );
    expect(windows.project('c:/Proj/Services/Users/Crud.vc.ts')).toBe('Services/Users/Crud.vc.ts');
    const text = "// unsaved\ntest('x').call('BROKEN');\n";
    const landed = shownByFile(
      ts,
      [answered({ file: 'C:\\PROJ\\Services\\Users\\Crud.vc.ts', line: 2, column: 11 })],
      { paths: windows, buffers: { 'Services/Users/Crud.vc.ts': text } },
      () => 'disk text, never read',
    );
    const key = windows.key('c:/Proj/Services/Users/Crud.vc.ts');
    expect(landed.texts.get(key)).toBe(text);
    expect(landed.shown.get(key)?.[0]?.start).toBe(text.indexOf('call'));
  });

  it("compares folders as the platform does, so pnpm's C:\\ path is inside c:\\proj", () => {
    expect(inside('C:\\proj\\node_modules\\.pnpm\\sdk\\cli.js', 'c:\\proj', true)).toBe(true);
    expect(inside('c:/proj', 'C:/Proj/', true)).toBe(true);
    expect(inside('c:/project2/cli.js', 'c:/proj', true)).toBe(false);
    expect(inside('/Work/proj/cli.js', '/work/proj', false)).toBe(false);
    expect(inside('/work/proj/cli.js', '/work/proj', false)).toBe(true);
  });

  describe('quick fixes', () => {
    const FIXABLE = `${DECLARE}
export const crud = testFile('Users CRUD').tests(
  test('getsUser').call('BROKEN'),
  test('twice').call("TWICE", { again: 'TWICE' }),
);
`;
    const certain = (from: string, to: string, extra: Partial<AnswerFix> = {}): AnswerFix => ({
      title: `use ${to}`,
      certain: true,
      edits: [{ from, to }],
      ...extra,
    });

    async function landed(fixes: readonly AnswerFix[], marker: string, source = FIXABLE) {
      const root = scratchRoot();
      const child = fakeChild();
      const h = harness(root, { 'a.vc.ts': source }, child);
      const file = join(root, 'a.vc.ts');
      h.vc('a.vc.ts');
      await settle(child, 1);
      child.runs[0]?.answer([answered(siteOf(file, source, marker, 1), { fixes })]);
      await vi.waitFor(() => expect(h.refreshes()).toBe(1));
      const at = (codes: number[] = [902001], text = source) => {
        const start = text.indexOf(marker.slice(1));
        return h.service.getCodeFixesAtPosition(file, start, start + 4, codes, {}, {});
      };
      return { h, file, at, child };
    }

    it('rewrites the one string literal a certain fix names, keeping its quotes', async () => {
      const { h, file, at } = await landed([certain('BROKEN', 'users#get')], ".call('BROKEN')");
      expect(at()).toEqual([
        {
          fixName: 'vibranium',
          description: 'vc: use users#get',
          changes: [
            {
              fileName: file,
              textChanges: [
                { span: { start: FIXABLE.indexOf("'BROKEN'"), length: 8 }, newText: "'users#get'" },
              ],
            },
          ],
        },
      ]);
      expect(h.service.getSupportedCodeFixes(file)).toContain('902001');
      expect(h.service.getSupportedCodeFixes()).toContain('902001');

      const edited = `// moved\n${FIXABLE}`;
      h.edit('a.vc.ts', edited);
      const start = edited.indexOf("call('BROKEN')");
      const [moved] = h.service.getCodeFixesAtPosition(file, start, start, [902001], {}, {});
      expect(moved?.changes[0]?.textChanges[0]?.span.start).toBe(edited.indexOf("'BROKEN'"));
    });

    it('leaves every other fix as text', async () => {
      const fixes = [
        certain('BROKEN', 'users#get', { certain: false }),
        certain('BROKEN', 'users#get', { edits: [] }),
        certain('MISSING', 'users#get'),
      ];
      const { at } = await landed(fixes, ".call('BROKEN')");
      expect(at()).toEqual([]);
      const right = await landed([certain('BROKEN', 'users#get')], ".call('BROKEN')");
      expect(right.at([902002])).toEqual([]);

      const twice = await landed([certain('TWICE', 'x')], '.call("TWICE"');
      expect(twice.at()).toEqual([]);
    });

    it('names every vc code as fixable before anything lands, as an editor asks once, first', () => {
      const h = harness(scratchRoot(), { 'a.vc.ts': FIXABLE }, fakeChild());
      const supported = h.service.getSupportedCodeFixes();
      for (const code of ['902001', '901019', '903101', '904028', '905159']) {
        expect(supported).toContain(code);
      }
      expect(supported).not.toContain('900000');
      expect(
        h.service.getSupportedCodeFixes(join(h.info.project.getCurrentDirectory(), 'a.vc.ts')),
      ).toContain('902001');
    });

    it('rewrites only a direct argument or a top-level property value, never a key, a nested value or a closure', async () => {
      const elsewhere = `${DECLARE}
const api = 'BROKEN';
export const crud = testFile('x').tests(
  test('t').call(api, { headers: { 'x-api': 'BROKEN' } }),
  test('k').call(api, { BROKEN: 1, make: () => 'BROKEN' }),
  test('v').call('users#get', { userId: 'BROKN' }),
);
`;
      const header = await landed([certain('BROKEN', 'users#get')], '.call(api, { h', elsewhere);
      expect(header.at()).toEqual([]);
      const keys = await landed([certain('BROKEN', 'users#get')], '.call(api, { B', elsewhere);
      expect(keys.at()).toEqual([]);
      const value = await landed([certain('BROKN', 'u1')], ".call('users#get'", elsewhere);
      expect(value.at()[0]?.changes[0]?.textChanges).toEqual([
        { span: { start: elsewhere.indexOf("'BROKN'"), length: 7 }, newText: "'u1'" },
      ]);
    });

    it('applies a refactor action only while the fix it names is still there', async () => {
      const fixes = [certain('BROKEN', 'users#get'), certain('BROKEN', 'users#list')];
      const { h, file, child } = await landed(fixes, ".call('BROKEN')");
      const start = FIXABLE.indexOf("call('BROKEN')");
      const [vc] = h.service
        .getApplicableRefactors(file, start, {})
        .filter((refactor) => refactor.name === 'vibranium');
      const [first, second] = vc?.actions ?? [];
      expect([first?.description, second?.description]).toEqual([
        'vc: use users#get',
        'vc: use users#list',
      ]);
      const apply = (name: string | undefined) =>
        h.service.getEditsForRefactor(file, {}, start, 'vibranium', name ?? '', {});
      expect(apply(second?.name)?.edits[0]?.textChanges[0]?.newText).toBe("'users#list'");

      h.edit('a.vc.ts', `${FIXABLE}// edited\n`);
      h.vc('a.vc.ts');
      await settle(child, 2);
      child.runs[1]?.answer([
        answered(siteOf(file, FIXABLE, ".call('BROKEN')", 1), { fixes: [fixes[1] as AnswerFix] }),
      ]);
      await vi.waitFor(() => expect(h.refreshes()).toBe(2));
      expect(apply(first?.name)).toBeUndefined();
      expect(apply(second?.name)?.edits[0]?.textChanges[0]?.newText).toBe("'users#list'");
    });

    it('writes the new value in the quotes the literal had', () => {
      expect(quoted("it's", "'")).toBe("'it\\'s'");
      expect(quoted('say "hi"\n', '"')).toBe('"say \\"hi\\"\\n"');
      expect(quoted('${a} `b` \\', '`')).toBe('`\\${a} \\`b\\` \\\\`');
    });
  });
});
