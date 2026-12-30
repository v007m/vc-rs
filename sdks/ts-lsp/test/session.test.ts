import { mkdirSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import ts from 'typescript';
import { type Diagnostic } from 'vscode-languageserver';
import { describe, expect, it, vi } from 'vitest';
import {
  type AnswerDiagnostic,
  type ChildRequest,
  type NodeHost,
} from '@v007m/vibranium-ts-plugin/worker';
import { Workspace, startSession, typescriptFor } from '../src/server.js';
import { Session, type Sink } from '../src/session.js';

function scratchRoot(files: Readonly<Record<string, string>> = {}): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-ts-lsp-')));
  const all: Record<string, string> = {
    'vibranium.config.yaml': 'name: scratch\n',
    'node_modules/@v007m/vibranium-sdk/package.json': '{"bin":{"vibranium-sdk":"./cli.js"}}\n',
    'node_modules/@v007m/vibranium-sdk/cli.js': '',
    ...files,
  };
  for (const [path, text] of Object.entries(all)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  return root;
}

const CRUD = `declare function test(id: string): { call(id: string, ...rest: unknown[]): unknown };
export const a = [
  test('getsUser').call('BROKEN'),
];
`;

const answered = (file: string, extra: Partial<AnswerDiagnostic> = {}): AnswerDiagnostic => {
  const line = CRUD.split('\n').findIndex((text) => text.includes(".call('BROKEN')"));
  const column = (CRUD.split('\n')[line]?.indexOf("call('BROKEN')") ?? 0) + 1;
  return {
    code: 'V2001',
    severity: 'error',
    message: 'unknown api BROKEN',
    text: 'no api has this ID',
    site: { file, line: line + 1, column },
    secondary: [],
    notes: [],
    help: [],
    fixes: [],
    ...extra,
  };
};

/** A session over a scratch root with a fake child each test answers, recording what it sends. */
function session(
  root: string,
  extra: {
    node?: string | undefined;
    quietMs?: number;
    windows?: boolean;
    rootOf?: (path: string) => string | undefined;
  } = {},
) {
  const runs: { request: ChildRequest; answer: (value: unknown) => void }[] = [];
  const run = (request: ChildRequest) =>
    new Promise<never>((resolve) =>
      runs.push({ request, answer: resolve as (value: unknown) => void }),
    );
  const published = new Map<string, Diagnostic[]>();
  const logs: string[] = [];
  const sink: Sink = {
    publish: (uri, diagnostics) => published.set(uri, diagnostics),
    log: (line) => logs.push(line),
  };
  const node = 'node' in extra ? extra.node : process.execPath;
  const windows = extra.windows === undefined ? {} : { windows: extra.windows };
  const rootOf = extra.rootOf === undefined ? {} : { rootOf: extra.rootOf };
  const s = new Session(
    ts,
    { root, node, debounce: 1, run, quietMs: extra.quietMs ?? 0, ...windows, ...rootOf },
    sink,
  );
  return { s, runs, published, logs, uri: (path: string) => pathToFileURL(join(root, path)).href };
}

describe('the LSP session', () => {
  it('checks the open files under the root and publishes at the builder call', async () => {
    const root = scratchRoot();
    const { s, runs, published, uri } = session(root);
    s.updated(uri('a.vc.ts'), CRUD);
    s.updated(uri('notes.json'), '{}');
    s.updated(uri('node_modules/x/y.ts'), '');
    s.updated(pathToFileURL(join(tmpdir(), 'elsewhere.vc.ts')).href, CRUD);
    s.updated('untitled:Untitled-1', CRUD);
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    expect(runs[0]?.request.buffers).toEqual({ 'a.vc.ts': CRUD });
    runs[0]?.answer({
      root,
      diagnostics: [answered(join(root, 'a.vc.ts'), { help: ['call one'] })],
    });
    await vi.waitFor(() => expect(published.get(uri('a.vc.ts'))).toHaveLength(1));
    const line = CRUD.split('\n').findIndex((text) => text.includes("call('BROKEN')"));
    const character = CRUD.split('\n')[line]?.indexOf("call('BROKEN')") ?? -1;
    expect(published.get(uri('a.vc.ts'))).toEqual([
      {
        range: {
          start: { line, character },
          end: { line, character: character + "call('BROKEN')".length },
        },
        severity: 1,
        code: 902001,
        source: 'vc',
        message: 'V2001 unknown api BROKEN\nno api has this ID\nhelp: call one',
      },
    ]);

    s.updated(uri('a.vc.ts'), `// moved\n${CRUD}`);
    expect(published.get(uri('a.vc.ts'))?.[0]?.range.start).toEqual({ line: line + 1, character });
    s.dispose();
  });

  it('offers the literal quick fix as a code action', async () => {
    const root = scratchRoot();
    const { s, runs, published, uri } = session(root);
    s.updated(uri('a.vc.ts'), CRUD);
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    const fixes = [
      { title: 'use users#get', certain: true, edits: [{ from: 'BROKEN', to: 'users#get' }] },
    ];
    runs[0]?.answer({ root, diagnostics: [answered(join(root, 'a.vc.ts'), { fixes })] });
    await vi.waitFor(() => expect(published.get(uri('a.vc.ts'))).toHaveLength(1));
    const range = published.get(uri('a.vc.ts'))?.[0]?.range;
    if (!range) throw new Error('no range');
    const [action] = s.codeActions(uri('a.vc.ts'), range);
    const line = range.start.line;
    const literal = CRUD.split('\n')[line]?.indexOf("'BROKEN'") ?? -1;
    expect(action).toMatchObject({
      title: 'vc: use users#get',
      kind: 'quickfix',
      edit: {
        changes: {
          [uri('a.vc.ts')]: [
            {
              range: { start: { line, character: literal }, end: { line, character: literal + 8 } },
              newText: "'users#get'",
            },
          ],
        },
      },
    });
    const far = { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } };
    expect(s.codeActions(uri('a.vc.ts'), far)).toEqual([]);
    expect(s.codeActions(uri('b.vc.ts'), range)).toEqual([]);
    s.dispose();
  });

  it('clears what a failed check leaves, with one note on each open code module', async () => {
    const root = scratchRoot();
    const { s, runs, published, logs, uri } = session(root);
    s.updated(uri('a.vc.ts'), CRUD);
    s.updated(uri('helper.ts'), 'export const h = 1;\n');
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    runs[0]?.answer({ root, diagnostics: [answered(join(root, 'a.vc.ts'))] });
    await vi.waitFor(() => expect(published.get(uri('a.vc.ts'))).toHaveLength(1));
    s.updated(uri('a.vc.ts'), `${CRUD}// edited\n`);
    await vi.waitFor(() => expect(runs).toHaveLength(2));
    runs[1]?.answer({ root, error: 'vibranium-sdk diagnose exited 1\nstack' });
    await vi.waitFor(() =>
      expect(published.get(uri('a.vc.ts'))).toMatchObject([
        {
          severity: 3,
          code: 900000,
          message: 'vc diagnostics failed: vibranium-sdk diagnose exited 1',
        },
      ]),
    );
    expect(published.get(uri('helper.ts'))).toEqual([]);
    expect(logs).toEqual(['vibranium-sdk diagnose exited 1\nstack']);
    s.dispose();
  });

  it('says nothing compiled on each open code module when a closed helper throws at load', async () => {
    const root = scratchRoot();
    const { s, runs, published, uri } = session(root);
    s.updated(uri('a.vc.ts'), CRUD);
    s.updated(uri('helper.ts'), '');
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    const load = answered(join(root, 'lib/boom.ts'), {
      code: 'load',
      message: 'Error: boom',
      text: '',
    });
    runs[0]?.answer({
      root,
      diagnostics: [{ ...load, site: { file: join(root, 'lib/boom.ts'), line: 2, column: 1 } }],
    });
    await vi.waitFor(() =>
      expect(published.get(uri('a.vc.ts'))).toMatchObject([
        {
          severity: 3,
          code: 900000,
          message:
            'vc diagnostics: nothing compiled \u2014 lib/boom.ts:2 failed to load: Error: boom',
        },
      ]),
    );
    expect(published.get(uri('helper.ts'))).toEqual([]);
    s.dispose();
  });

  it('checks again when a watched api file or a closed helper changes, never for noise', async () => {
    const root = scratchRoot();
    const { s, runs, uri } = session(root);
    s.updated(uri('a.vc.ts'), CRUD);
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    runs[0]?.answer({ root, diagnostics: [] });
    for (const noise of ['a.vc.ts', 'node_modules/x/y.yaml', '.git/config.yaml', 'notes.md']) {
      s.changed(uri(noise));
    }
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(runs).toHaveLength(1);
    s.changed(uri('services/users/users.api.yaml'));
    await vi.waitFor(() => expect(runs).toHaveLength(2));
    runs[1]?.answer({ root, diagnostics: [] });
    // A change before the answer lands is the check's own; this one comes after.
    await new Promise((resolve) => setTimeout(resolve, 10));
    s.changed(uri('lib/helper.ts'));
    await vi.waitFor(() => expect(runs).toHaveLength(3));
    s.dispose();
  });

  it('never loops on a file a module writes as it loads, yet sees a real change to it later', async () => {
    const root = scratchRoot();
    const seed = join(root, 'fixtures', 'seed.yaml');
    mkdirSync(dirname(seed), { recursive: true });
    const { s, runs, uri } = session(root, { quietMs: 100 });
    const loads = () => {
      writeFileSync(seed, 'users: [ada]\n');
      s.changed(pathToFileURL(seed).href);
    };
    s.updated(uri('a.vc.ts'), CRUD);
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    loads();
    runs[0]?.answer({ root, diagnostics: [] });
    await new Promise((resolve) => setTimeout(resolve, 200));
    loads();
    s.changed(uri('dist/bundle.js'));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(runs).toHaveLength(1);
    writeFileSync(seed, 'users: [ada, grace]\n');
    s.changed(pathToFileURL(seed).href);
    await vi.waitFor(() => expect(runs).toHaveLength(2));
    s.dispose();
  });

  it('takes a relative node option from the workspace folder', () => {
    const root = scratchRoot({ 'api/x.ts': '' });
    const folder = join(root, 'api');
    const asked: string[] = [];
    const sink: Sink = { publish: () => undefined, log: () => undefined };
    const started = startSession(folder, { node: 'bin/node' }, sink, {
      host: {
        execPath: '/electron',
        version: 'v20.0.0',
        electron: true,
        path: '',
        windows: false,
        versionOf: (path) => (asked.push(path), 'v22.18.0'),
      },
    });
    expect(asked).toEqual([join(folder, 'bin', 'node')]);
    (started as Session).dispose();
  });

  it('publishes an unopened file in its own case, though keys fold case as on Windows', async () => {
    const root = scratchRoot({ 'Lib/Helper.ts': 'export const h = 1;\n' });
    const { s, runs, published, uri } = session(root, { windows: true });
    s.updated(uri('a.vc.ts'), CRUD);
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    const helper = join(root, 'Lib', 'Helper.ts');
    const site = { file: helper, line: 1, column: 14 };
    const label = { text: 'used here', site: { file: helper, line: 1, column: 1 } };
    runs[0]?.answer({
      root,
      diagnostics: [
        answered(join(root, 'a.vc.ts'), { secondary: [label] }),
        answered('', { site }),
      ],
    });
    await vi.waitFor(() => expect(published.get(uri('Lib/Helper.ts'))).toHaveLength(1));
    expect(
      [...published.keys()].every((key) => key === uri('a.vc.ts') || key === uri('Lib/Helper.ts')),
    ).toBe(true);
    const [shown] = published.get(uri('a.vc.ts')) ?? [];
    expect(shown?.relatedInformation?.[0]?.location.uri).toBe(uri('Lib/Helper.ts'));
    s.dispose();
  });

  it('owns files by root compared folded, as Windows names one root c:/ and C:\\', async () => {
    const root = scratchRoot({
      'Lib/Helper.ts': 'export const h = 1;\n',
      'Lib/Other.ts': 'export const o = 1;\n',
    });
    // The workspace finds roots from native paths (`C:\…`); the session names files `c:/…`.
    const asked: string[] = [];
    const rootOf = (path: string) => {
      asked.push(path);
      return root.replaceAll('/', '\\').toUpperCase();
    };
    const { s, runs, published, uri } = session(root, { windows: true, rootOf });
    s.updated(uri('a.vc.ts'), CRUD);
    s.updated(uri('Lib/Other.ts'), 'export const o = 1;\n');
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    const [helper, other] = [join(root, 'Lib', 'Helper.ts'), join(root, 'Lib', 'Other.ts')];
    runs[0]?.answer({
      root,
      diagnostics: [
        answered('', { site: { file: helper, line: 1, column: 14 } }),
        answered('', { site: { file: other, line: 1, column: 14 } }),
      ],
    });
    await vi.waitFor(() => expect(published.get(uri('Lib/Helper.ts'))).toHaveLength(1));
    expect(published.get(uri('Lib/Other.ts'))).toHaveLength(1);
    expect(asked).toContain(helper);
    s.closed(uri('Lib/Other.ts'));
    await vi.waitFor(() => expect(runs).toHaveLength(2));
    runs[1]?.answer({ root, diagnostics: [] });
    await vi.waitFor(() => expect(published.get(uri('Lib/Other.ts'))).toEqual([]));
    expect(published.get(uri('Lib/Helper.ts'))).toEqual([]);
    s.dispose();
  });

  it('checks again when a document closes, so its unsaved text stops counting', async () => {
    const root = scratchRoot();
    const { s, runs, uri } = session(root);
    s.updated(uri('a.vc.ts'), CRUD);
    s.updated(uri('helper.ts'), 'export const h = 1;\n');
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    runs[0]?.answer({ root, diagnostics: [] });
    await new Promise((resolve) => setTimeout(resolve, 10));
    s.closed(uri('helper.ts'));
    await vi.waitFor(() => expect(runs).toHaveLength(2));
    expect(Object.keys(runs[1]?.request.buffers ?? {})).toEqual(['a.vc.ts']);
    s.dispose();
  });

  it('takes down the note a document showed when it closes, with or without a worker', async () => {
    const root = scratchRoot();
    const quiet = session(root, { node: undefined });
    quiet.s.updated(quiet.uri('a.vc.ts'), CRUD);
    expect(quiet.published.get(quiet.uri('a.vc.ts'))).toHaveLength(1);
    quiet.s.closed(quiet.uri('a.vc.ts'));
    expect(quiet.published.get(quiet.uri('a.vc.ts'))).toEqual([]);

    const failing = session(root);
    failing.s.updated(failing.uri('a.vc.ts'), CRUD);
    await vi.waitFor(() => expect(failing.runs).toHaveLength(1));
    failing.runs[0]?.answer({ root, error: 'vc sidecar crashed' });
    await vi.waitFor(() => expect(failing.published.get(failing.uri('a.vc.ts'))).toHaveLength(1));
    failing.s.updated(failing.uri('b.vc.ts'), CRUD);
    expect(failing.published.get(failing.uri('b.vc.ts'))).toHaveLength(1);
    failing.s.closed(failing.uri('b.vc.ts'));
    expect(failing.published.get(failing.uri('b.vc.ts'))).toEqual([]);
    failing.s.dispose();
  });

  it('never sends an open declaration file or checks for it', async () => {
    const root = scratchRoot();
    const { s, runs, uri } = session(root);
    s.updated(uri('types.d.ts'), 'export declare const x: number;\n');
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(runs).toHaveLength(0);
    s.updated(uri('a.vc.ts'), CRUD);
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    expect(Object.keys(runs[0]?.request.buffers ?? {})).toEqual(['a.vc.ts']);
    s.dispose();
  });

  it('starts without the SDK and says so until it is installed', () => {
    const noSdk = scratchRoot({ 'node_modules/@v007m/vibranium-sdk/package.json': '{}' });
    const sink: Sink = { publish: () => undefined, log: () => undefined };
    const started = startSession(noSdk, {}, sink);
    expect(started).toBeInstanceOf(Session);
    (started as Session).dispose();
  });

  it('skips a check while an open code module will not parse', async () => {
    const root = scratchRoot();
    const { s, runs, uri } = session(root);
    s.updated(uri('a.vc.ts'), 'export const = ;\n');
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(runs).toHaveLength(0);
    s.dispose();
  });

  it('says Node 22.18 is needed on each code module when no Node fits', () => {
    const root = scratchRoot();
    const { s, runs, published, uri } = session(root, { node: undefined });
    s.updated(uri('a.vc.ts'), CRUD);
    s.updated(uri('helper.ts'), '');
    expect(runs).toHaveLength(0);
    expect(published.get(uri('a.vc.ts'))?.[0]?.message).toMatch(/need Node 22\.18 or later/);
    expect(published.get(uri('helper.ts'))).toEqual([]);
  });
});

describe('starting the LSP', () => {
  const sink: Sink = { publish: () => undefined, log: () => undefined };
  const host: NodeHost = {
    execPath: process.execPath,
    version: process.version,
    electron: false,
    path: undefined,
    windows: false,
    versionOf: () => undefined,
  };

  it('starts in a folder under a project root with its SDK', () => {
    const root = scratchRoot({ 'api/x.ts': '' });
    const started = startSession(join(root, 'api'), {}, sink, { host });
    expect(started).toBeInstanceOf(Session);
    (started as Session).dispose();
  });

  it('stays off, saying why: disabled, or no config root', () => {
    expect(startSession(scratchRoot(), { enabled: false }, sink, { host })).toBe(
      'off in the initialization options',
    );
    const bare = realpathSync(mkdtempSync(join(tmpdir(), 'vc-ts-lsp-bare-')));
    expect(startSession(bare, {}, sink, { host })).toBe(
      'no vibranium.config.yaml at or above the document: off',
    );
  });

  it("parses with the project's typescript, else the one beside the server", () => {
    // pnpm's bin shim sets NODE_PATH to its store, so "not installed" cannot happen here.
    const root = scratchRoot();
    expect(typescriptFor(root).versionMajorMinor).toBe(ts.versionMajorMinor);
  });

  it('passes over a TypeScript 7 project copy to an aliased TypeScript 6 beside it', () => {
    const fake = (version: string) =>
      `module.exports = { version: '${version}', versionMajorMinor: '${version.slice(0, 3)}' };`;
    const root = scratchRoot({
      'node_modules/typescript/package.json': '{"name":"typescript","main":"index.js"}',
      'node_modules/typescript/index.js': fake('7.0.0'),
      'node_modules/typescript6/package.json': '{"name":"typescript","main":"index.js"}',
      'node_modules/typescript6/index.js': fake('6.0.9'),
    });
    expect(typescriptFor(root).version).toBe('6.0.9');
    const seven = scratchRoot({
      'node_modules/typescript/package.json': '{"name":"typescript","main":"index.js"}',
      'node_modules/typescript/index.js': fake('7.0.0'),
    });
    expect(typescriptFor(seven).versionMajorMinor).toBe(ts.versionMajorMinor);
  });

  it('passes over a typescript with no JavaScript API to the aliased copy', () => {
    const root = scratchRoot({
      'node_modules/typescript/package.json': '{"name":"typescript","main":"index.js"}',
      'node_modules/typescript/index.js': 'module.exports = {};',
      'node_modules/typescript6/package.json': '{"name":"typescript","main":"index.js"}',
      'node_modules/typescript6/index.js':
        "module.exports = { version: '6.0.9', versionMajorMinor: '6.0' };",
    });
    expect(typescriptFor(root).version).toBe('6.0.9');
  });

  it('starts a session once the folder becomes a project, without a restart', () => {
    const top = realpathSync(mkdtempSync(join(tmpdir(), 'vc-ts-lsp-later-')));
    const logs: string[] = [];
    const roots = new Workspace(
      top,
      {},
      { publish: () => undefined, log: (line) => logs.push(line) },
      { host },
    );
    const doc = pathToFileURL(join(top, 'a.vc.ts')).href;
    expect(roots.sessionFor(doc)).toBeUndefined();
    writeFileSync(join(top, 'vibranium.config.yaml'), 'name: later\n');
    expect(roots.sessionFor(doc)).toBeInstanceOf(Session);
    roots.dispose();
  });

  it('gives a session that starts late every document already open under its root', async () => {
    const top = realpathSync(mkdtempSync(join(tmpdir(), 'vc-ts-lsp-late-')));
    const runs: ChildRequest[] = [];
    const run = (request: ChildRequest) => {
      runs.push(request);
      return Promise.resolve({ root: request.root, diagnostics: [] });
    };
    const open = [
      { uri: pathToFileURL(join(top, 'a.vc.ts')).href, getText: () => CRUD },
      { uri: pathToFileURL(join(top, 'b.vc.ts')).href, getText: () => CRUD },
      { uri: pathToFileURL(join(tmpdir(), 'elsewhere.vc.ts')).href, getText: () => CRUD },
    ];
    const roots = new Workspace(top, { debounce: 1 }, sink, { host, run, open: () => open });
    expect(roots.sessionFor(open[0]?.uri ?? '')).toBeUndefined();
    expect(roots.sessionFor(open[1]?.uri ?? '')).toBeUndefined();
    writeFileSync(join(top, 'vibranium.config.yaml'), 'name: late\n');
    mkdirSync(join(top, 'node_modules/@v007m/vibranium-sdk'), { recursive: true });
    writeFileSync(
      join(top, 'node_modules/@v007m/vibranium-sdk/package.json'),
      '{"bin":{"vibranium-sdk":"./cli.js"}}\n',
    );
    writeFileSync(join(top, 'node_modules/@v007m/vibranium-sdk/cli.js'), '');
    roots.sessionFor(open[1]?.uri ?? '')?.updated(open[1]?.uri ?? '', `${CRUD}// edited\n`);
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    expect(Object.keys(runs[0]?.buffers ?? {}).sort()).toEqual(['a.vc.ts', 'b.vc.ts']);
    expect(runs[0]?.buffers['b.vc.ts']).toContain('// edited');
    roots.dispose();
  });

  it("leaves a nested project's files to its own session, for buffers, publishes and watches", async () => {
    const outer = scratchRoot({
      'inner/vibranium.config.yaml': 'name: inner\n',
      'inner/node_modules/@v007m/vibranium-sdk/package.json':
        '{"bin":{"vibranium-sdk":"./cli.js"}}\n',
      'inner/node_modules/@v007m/vibranium-sdk/cli.js': '',
    });
    const inner = join(outer, 'inner');
    const innerDoc = pathToFileURL(join(inner, 'b.vc.ts')).href;
    const outerDoc = pathToFileURL(join(outer, 'a.vc.ts')).href;
    const runs: ChildRequest[] = [];
    const run = (request: ChildRequest) => {
      runs.push(request);
      const diagnostics =
        request.root === outer
          ? [answered(join(inner, 'b.vc.ts'), { message: 'found by the outer check' })]
          : [];
      return Promise.resolve({ root: request.root, diagnostics });
    };
    const publishes: { uri: string; count: number }[] = [];
    const record: Sink = {
      publish: (uri, diagnostics) => publishes.push({ uri, count: diagnostics.length }),
      log: () => undefined,
    };
    const open = [
      { uri: outerDoc, getText: () => CRUD },
      { uri: innerDoc, getText: () => CRUD },
    ];
    const roots = new Workspace(outer, { debounce: 1 }, record, { host, run, open: () => open });
    const outerSession = roots.sessionFor(outerDoc);
    const innerSession = roots.sessionFor(innerDoc);
    expect(innerSession).not.toBe(outerSession);
    outerSession?.updated(innerDoc, CRUD);
    await vi.waitFor(() =>
      expect(runs.map((request) => request.root).sort()).toEqual([outer, inner]),
    );
    const sent = (root: string) =>
      Object.keys(runs.find((request) => request.root === root)?.buffers ?? {});
    expect(sent(outer)).toEqual(['a.vc.ts']);
    expect(sent(inner)).toEqual(['b.vc.ts']);
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(
      publishes.filter((published) => published.uri === innerDoc && published.count > 0),
    ).toEqual([]);

    roots.dispose();

    // A watched change under the inner project starts only the inner check.
    runs.length = 0;
    const watched = new Workspace(outer, { debounce: 1 }, sink, { host, run, open: () => [] });
    watched.sessionFor(outerDoc);
    watched.sessionFor(innerDoc);
    mkdirSync(join(inner, 'services'), { recursive: true });
    writeFileSync(join(inner, 'services', 'users.api.yaml'), 'apis: []\n');
    watched.changed(pathToFileURL(join(inner, 'services', 'users.api.yaml')).href);
    await vi.waitFor(() => expect(runs).toHaveLength(1));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(runs.map((request) => request.root)).toEqual([inner]);
    watched.dispose();
  });

  it('moves an open document to a project made under its root, clearing the outer side first', async () => {
    const outer = scratchRoot({
      'inner/node_modules/@v007m/vibranium-sdk/package.json':
        '{"bin":{"vibranium-sdk":"./cli.js"}}\n',
      'inner/node_modules/@v007m/vibranium-sdk/cli.js': '',
    });
    const inner = join(outer, 'inner');
    const doc = pathToFileURL(join(inner, 'b.vc.ts')).href;
    const runs: ChildRequest[] = [];
    const run = (request: ChildRequest) => {
      runs.push(request);
      const mine = request.root === outer && 'inner/b.vc.ts' in request.buffers;
      const diagnostics = mine ? [answered(join(inner, 'b.vc.ts'))] : [];
      return Promise.resolve({ root: request.root, diagnostics });
    };
    const publishes: { uri: string; count: number }[] = [];
    const record: Sink = {
      publish: (uri, diagnostics) => publishes.push({ uri, count: diagnostics.length }),
      log: () => undefined,
    };
    const open = [{ uri: doc, getText: () => CRUD }];
    const roots = new Workspace(outer, { debounce: 1 }, record, { host, run, open: () => open });
    const outerSession = roots.sessionFor(doc);
    await vi.waitFor(() => expect(publishes).toContainEqual({ uri: doc, count: 1 }));

    writeFileSync(join(inner, 'vibranium.config.yaml'), 'name: inner\n');
    const before = publishes.length;
    roots.changed(pathToFileURL(join(inner, 'vibranium.config.yaml')).href);
    expect(publishes.slice(before)).toEqual([{ uri: doc, count: 0 }]);
    await vi.waitFor(() => expect(runs).toHaveLength(2));
    expect(runs[1]?.root).toBe(outer);
    expect(Object.keys(runs[1]?.buffers ?? {})).toEqual([]);

    const innerSession = roots.sessionFor(doc);
    expect(innerSession).toBeInstanceOf(Session);
    expect(innerSession).not.toBe(outerSession);
    await vi.waitFor(() => expect(runs).toHaveLength(3));
    expect(runs[2]?.root).toBe(inner);
    expect(Object.keys(runs[2]?.buffers ?? {})).toEqual(['b.vc.ts']);
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(publishes.filter((published) => published.uri === doc).at(-1)?.count).toBe(0);
    roots.dispose();
  });

  it('moves an open document on its next edit after vc init, with no file watches', async () => {
    const outer = scratchRoot({
      'inner/node_modules/@v007m/vibranium-sdk/package.json':
        '{"bin":{"vibranium-sdk":"./cli.js"}}\n',
      'inner/node_modules/@v007m/vibranium-sdk/cli.js': '',
    });
    const inner = join(outer, 'inner');
    const doc = pathToFileURL(join(inner, 'b.vc.ts')).href;
    const runs: ChildRequest[] = [];
    const run = (request: ChildRequest) => {
      runs.push(request);
      const mine = request.root === outer && 'inner/b.vc.ts' in request.buffers;
      const diagnostics = mine ? [answered(join(inner, 'b.vc.ts'))] : [];
      return Promise.resolve({ root: request.root, diagnostics });
    };
    const publishes: { uri: string; count: number }[] = [];
    const record: Sink = {
      publish: (uri, diagnostics) => publishes.push({ uri, count: diagnostics.length }),
      log: () => undefined,
    };
    const roots = new Workspace(outer, { debounce: 1 }, record, { host, run });
    // As the server routes each edit: no watched-file event ever arrives.
    const edit = (text: string) => roots.sessionFor(doc)?.updated(doc, text);
    edit(CRUD);
    await vi.waitFor(() => expect(publishes).toContainEqual({ uri: doc, count: 1 }));
    const outerSession = roots.sessionFor(doc);

    writeFileSync(join(inner, 'vibranium.config.yaml'), 'name: inner\n');
    const before = publishes.length;
    edit(`${CRUD}// edited\n`);
    expect(publishes.slice(before)).toEqual([{ uri: doc, count: 0 }]);
    expect(roots.sessionFor(doc)).not.toBe(outerSession);
    await vi.waitFor(() => expect(runs.map((request) => request.root)).toContain(inner));
    await vi.waitFor(() => expect(runs).toHaveLength(3));
    const inners = runs.filter((request) => request.root === inner);
    expect(inners.map((request) => Object.keys(request.buffers))).toEqual([['b.vc.ts']]);
    expect(runs.filter((request) => request.root === outer).at(-1)?.buffers).toEqual({});
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(
      publishes.filter((published) => published.uri === doc && published.count > 0),
    ).toHaveLength(1);
    roots.dispose();
  });

  it('finds the root of each document, one session per root, in a monorepo', () => {
    const top = realpathSync(mkdtempSync(join(tmpdir(), 'vc-ts-lsp-mono-')));
    const api = scratchRoot();
    const web = scratchRoot();
    const roots = new Workspace(top, {}, sink, { host });
    const inApi = roots.sessionFor(pathToFileURL(join(api, 'services', 'a.vc.ts')).href);
    expect(inApi).toBeInstanceOf(Session);
    expect(roots.sessionFor(pathToFileURL(join(api, 'b.vc.ts')).href)).toBe(inApi);
    const inWeb = roots.sessionFor(pathToFileURL(join(web, 'c.vc.ts')).href);
    expect(inWeb).toBeInstanceOf(Session);
    expect(inWeb).not.toBe(inApi);
    expect(roots.sessionFor(pathToFileURL(join(top, 'loose.ts')).href)).toBeUndefined();
    roots.dispose();
  });
});
