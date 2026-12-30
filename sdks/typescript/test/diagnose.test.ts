import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { describe, expect, it } from 'vitest';
import { main } from '../src/build/cli.js';
import { type Diagnostic } from '../src/engine/diagnostics.js';
import { type AddedFile } from '../src/engine/project.js';
import {
  DIAGNOSED,
  type DiagnoseAnswer,
  diagnoseCommand,
  diagnosed,
  loadError,
  loadSite,
} from '../src/editor/diagnose.js';
import { bufferFormat } from '../src/editor/buffers.js';

const FAKE = fileURLToPath(new URL('./fixtures/fake-vc.mjs', import.meta.url));
const SDK = pathToFileURL(fileURLToPath(new URL('../src/index.ts', import.meta.url))).href;
const BUFFERS = pathToFileURL(
  fileURLToPath(new URL('../src/editor/buffers.ts', import.meta.url)),
).href;

function projectWith(files: Readonly<Record<string, string>>): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-diagnose-')));
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text.replaceAll('@v007m/vibranium-sdk', SDK));
  }
  return root;
}

const lineIn = (text: string, marker: string): number =>
  text.split('\n').findIndex((line) => line.includes(marker)) + 1;

const env = (bin = FAKE): NodeJS.ProcessEnv => ({ ...process.env, VIBRANIUM_BIN: bin });
const MISSING = '/no/such/vc';

async function answer(root: string, input: string, bin = FAKE): Promise<DiagnoseAnswer> {
  const line = await diagnoseCommand(input, { root, env: env(bin) });
  expect(line.startsWith(DIAGNOSED)).toBe(true);
  return JSON.parse(line.slice(DIAGNOSED.length)) as DiagnoseAnswer;
}

const BROKEN = `import { test, testFile } from '@v007m/vibranium-sdk';

export const broken = testFile('Broken').tests(
  test('callsNothing').call('BROKEN'), // SITE:broken
);
`;

describe('vibranium-sdk diagnose', () => {
  it('answers each diagnostic at its builder call, with a fix as string scalars', async () => {
    const root = projectWith({ 'services/users/broken.vc.ts': BROKEN });
    expect(await answer(root, '{"buffers":{}}')).toMatchObject({
      root,
      diagnostics: [
        {
          code: 'V2001',
          severity: 'error',
          message: 'unknown api BROKEN',
          text: 'no api has this ID',
          site: {
            file: join(root, 'services/users/broken.vc.ts'),
            line: lineIn(BROKEN, 'SITE:broken'),
          },
          at: { file: '.vibranium/build/ts/services/users/broken.test.yaml' },
          secondary: [{ at: { file: 'services/users/users.api.yaml' }, text: 'apis are here' }],
          notes: ['IDs are case-sensitive'],
          help: ['call an api that exists'],
          fixes: [
            { title: 'use users#get', certain: true, edits: [{ from: 'BROKEN', to: 'users#get' }] },
          ],
        },
      ],
    });
  });

  it('reports a module that throws at its first frame in the project, and compiles nothing', async () => {
    const throws = `const n = 1;\nthrow new Error('no fixtures ' + n); // SITE:throws\n`;
    const root = projectWith({ 'services/a/a.vc.ts': throws });
    expect(await answer(root, '{}', MISSING)).toEqual({
      root,
      diagnostics: [
        {
          code: 'load',
          severity: 'error',
          message: 'Error: no fixtures 1',
          site: {
            file: join(root, 'services/a/a.vc.ts'),
            line: lineIn(throws, 'SITE:throws'),
            column: expect.any(Number),
          },
          text: '',
          secondary: [],
          notes: [],
          help: [],
          fixes: [],
        },
      ],
    });
  });

  it.skipIf(process.platform === 'win32' || process.getuid?.() === 0)(
    'answers a failed check, never an empty one, when loading fails with no place to show it',
    async () => {
      const root = projectWith({ 'services/a/a.vc.ts': BROKEN, 'services/locked/x.ts': '' });
      chmodSync(join(root, 'services/locked'), 0o000);
      try {
        const found = await answer(root, '{}', MISSING);
        expect(found).toEqual({
          root,
          error: expect.stringMatching(/^nothing compiled: Error: EACCES/),
        });
      } finally {
        chmodSync(join(root, 'services/locked'), 0o755);
      }
    },
  );

  it('starts no sidecar with no code module, and says why when it cannot start one', async () => {
    const empty = projectWith({ 'services/a/a.test.yaml': 'tests: []\n' });
    expect(await answer(empty, '{}', MISSING)).toEqual({ root: empty, diagnostics: [] });

    const root = projectWith({ 'services/users/broken.vc.ts': BROKEN });
    const failed = await answer(root, '{}', MISSING);
    expect(failed).toHaveProperty('error');
  });

  it('refuses input that is not a map of texts', async () => {
    const root = projectWith({});
    for (const input of ['not json', '{"buffers":{"a.vc.ts":1}}', '{"buffers":"a"}']) {
      const failed = (await answer(root, input)) as { error: string };
      expect(failed.error).toMatch(/^bad input: /);
    }
  });

  it('prints its answer on one prefixed line from `vibranium-sdk diagnose`', async () => {
    const root = projectWith({ 'services/users/broken.vc.ts': BROKEN });
    const lines: string[] = [];
    const exit = await main(['diagnose'], {
      root,
      env: env(),
      input: '{"buffers":{}}',
      print: (line) => lines.push(line),
    });
    expect(exit).toBe(0);
    expect(lines).toHaveLength(1);
    expect(lines[0]).toMatch(/^vibranium-diagnostics \{"root":/);

    const usage: string[] = [];
    await main(['--help'], { print: (line) => usage.push(line) });
    expect(usage[0]).toContain('| diagnose');
  });

  it('keeps a fix whole only when every edit replaces a whole string scalar', () => {
    const text = 'tests:\n  - id: callsNothing\n    call: "BROKEN"\n    repeat: 2\n';
    const file = '.vibranium/build/ts/a.test.yaml';
    const added = new Map([[file, { text } as AddedFile]]);
    const at = (word: string) => Buffer.byteLength(text.slice(0, text.indexOf(word)));
    const fix = (start: number, end: number, newText: string) => ({
      title: 't',
      certain: true,
      edits: [{ file, start, end, newText }],
    });
    const item = {
      fixes: [
        fix(at('"BROKEN"'), at('"BROKEN"') + 8, "'users#get'"),
        fix(at('BROKEN'), at('BROKEN') + 3, 'x'),
        fix(at('2'), at('2') + 1, '3'),
        fix(at('callsNothing'), at('callsNothing') + 12, '[a]'),
        fix(at('"BROKEN"'), at('"BROKEN"') + 8, '[unclosed'),
      ],
    } as unknown as Diagnostic;
    expect(diagnosed(item, added).fixes.map((each) => each.edits)).toEqual([
      [{ from: 'BROKEN', to: 'users#get' }],
      [],
      [],
      [],
      [],
    ]);
  });
});

/**
 * What a plain `node` throws importing (or, as CommonJS loads it, requiring) `path` in `root`,
 * rebuilt here with its stack: a require names files by path, an import by URL.
 */
function thrownBy(root: string, path: string, how: 'import' | 'require' = 'import'): unknown {
  const target =
    how === 'import'
      ? `import(${JSON.stringify(pathToFileURL(join(root, path)).href)})`
      : `Promise.resolve().then(() => createRequire(import.meta.url)(${JSON.stringify(join(root, path))}))`;
  const script = `import { createRequire } from 'node:module';
${target}.catch((e) =>
    console.log(JSON.stringify({ error: e instanceof Error, name: e?.name, message: e?.message, stack: e?.stack, value: String(e) })));`;
  const child = spawnSync(process.execPath, ['--input-type=module', '-e', script], {
    cwd: root,
    encoding: 'utf8',
  });
  const caught = JSON.parse(child.stdout) as {
    error: boolean;
    name: string;
    message: string;
    stack: string;
    value: string;
  };
  if (!caught.error) return caught.value;
  return Object.assign(new Error(caught.message), { name: caught.name, stack: caught.stack });
}

describe('a module that will not load', () => {
  const root = projectWith({
    'package.json': '{"type":"module"}\n',
    'enum.vc.ts': 'export const a = 1;\n  enum Color { Red }\nexport const b = Color.Red;\n',
    'uses.vc.ts': "import { h } from './helper.ts';\nexport const a = h;\n",
    'helper.ts': 'export const h = 1;\nexport const = ;\n',
    'missing.vc.ts': "import { x } from './gone.ts';\nexport const a = x;\n",
    'string.vc.ts': "throw 'plain';\n",
    'enum.vc.cts': 'const a = 1;\n  enum Color { Red }\nmodule.exports = { a, b: Color.Red };\n',
    'requires.vc.cts': "const { h } = require('./helper.cts');\nmodule.exports = { a: h };\n",
    'helper.cts': 'const h = 1;\nconst = ;\nmodule.exports = { h };\n',
  });
  const at = (path: string) => join(root, path);

  it('shows an enum Node cannot strip, and a syntax error in a helper, where they are', () => {
    expect(loadError(root, thrownBy(root, 'enum.vc.ts'), at('enum.vc.ts'))).toMatchObject({
      code: 'load',
      message: 'SyntaxError: TypeScript enum is not supported in strip-only mode',
      site: { file: at('enum.vc.ts'), line: 2, column: 3 },
    });
    expect(loadError(root, thrownBy(root, 'uses.vc.ts'), at('uses.vc.ts'))).toMatchObject({
      message: expect.stringMatching(/^SyntaxError: /),
      site: { file: at('helper.ts'), line: 2, column: 14 },
    });
  });

  it('places a load error in a project that itself lives under a node_modules folder', () => {
    const root = join(tmpdir(), 'node_modules', 'proj');
    const error = new Error('boom');
    error.stack = [
      'Error: boom',
      `    at dep (${join(root, 'node_modules', 'dep', 'index.js')}:1:1)`,
      `    at ${pathToFileURL(join(root, 'a.vc.ts')).href}:2:3`,
    ].join('\n');
    expect(loadSite(root, error)).toEqual({ file: join(root, 'a.vc.ts'), line: 2, column: 3 });
  });

  it('shows a CommonJS enum, and a syntax error in a required helper, where they are', () => {
    expect(
      loadError(root, thrownBy(root, 'enum.vc.cts', 'require'), at('enum.vc.cts')),
    ).toMatchObject({
      code: 'load',
      site: { file: at('enum.vc.cts'), line: 2, column: 3 },
    });
    expect(
      loadError(root, thrownBy(root, 'requires.vc.cts', 'require'), at('requires.vc.cts')),
    ).toMatchObject({
      code: 'load',
      site: { file: at('helper.cts'), line: 2, column: 7 },
    });
  });

  it('reads a parse error named by a plain POSIX or Windows path, as some Nodes give CommonJS', () => {
    const posix = new Error('Unexpected token');
    posix.stack = [`${at('helper.cts')}:2`, 'const = ;', '      ^', '', 'SyntaxError: x'].join(
      '\n',
    );
    expect(loadSite(root, posix)).toEqual({ file: at('helper.cts'), line: 2, column: 7 });

    const winRoot = 'C:\\proj';
    const windows = new Error('Unexpected token');
    windows.stack = ['C:\\proj\\enum.vc.cts:3', 'enum A {}', '', 'SyntaxError: x'].join('\n');
    const site = loadSite(winRoot, windows);
    if (process.platform === 'win32') {
      expect(site).toEqual({ file: 'C:\\proj\\enum.vc.cts', line: 3, column: 1 });
    } else {
      expect(site).toBeUndefined();
    }
  });

  it('shows a missing import or a thrown string at the loading module, 1:1', () => {
    expect(loadError(root, thrownBy(root, 'missing.vc.ts'), at('missing.vc.ts'))).toMatchObject({
      message: expect.stringMatching(/^Error: Cannot find module /),
      site: { file: at('missing.vc.ts'), line: 1, column: 1 },
    });
    expect(loadError(root, thrownBy(root, 'string.vc.ts'), at('string.vc.ts'))).toMatchObject({
      message: 'plain',
      site: { file: at('string.vc.ts'), line: 1, column: 1 },
    });
    expect(loadError(root, 'plain').site).toBeUndefined();
  });
});

describe('the buffer load hook', () => {
  it("takes a buffer's module format from its own text when the package has no type", () => {
    const root = projectWith({
      'esm-now.vc.ts': 'const value = 1;\nmodule.exports = { value };\n',
      'cjs-now.ts': "export const value = 'disk';\n",
      'package.json': '{"name":"untyped"}\n',
    });
    const buffers = {
      'esm-now.vc.ts':
        "import { join } from 'node:path';\nexport const value: string = join('a', 'b');\n",
      'cjs-now.ts': "const value: string = 'buffer';\nmodule.exports = { value };\n",
    };
    const script = `
      const { serveBuffers } = await import(${JSON.stringify(BUFFERS)});
      serveBuffers(process.cwd(), ${JSON.stringify(buffers)});
      const esm = await import('./esm-now.vc.ts');
      const cjs = await import('./cjs-now.ts');
      console.log(JSON.stringify({ esm: esm.value, cjs: cjs.default.value }));
    `;
    const child = spawnSync(process.execPath, ['--input-type=module', '-e', script], {
      cwd: root,
      encoding: 'utf8',
    });
    expect(child.stdout ? JSON.parse(child.stdout) : child.stderr).toEqual({
      esm: join('a', 'b'),
      cjs: 'buffer',
    });
  });

  it('keeps the disk format where Node never detects one', () => {
    const typed = projectWith({ 'package.json': '{"type":"commonjs"}\n', 'a.ts': '', 'b.mts': '' });
    const untyped = projectWith({ 'package.json': '{}\n', 'b.mts': '', 'c.ts': '' });
    const url = (root: string, path: string) => pathToFileURL(join(root, path)).href;
    const esm = 'export const a: number = 1;\n';
    expect(bufferFormat(url(typed, 'a.ts'), esm, 'commonjs-typescript')).toBe(
      'commonjs-typescript',
    );
    expect(bufferFormat(url(untyped, 'b.mts'), 'module.exports = 1;\n', 'module-typescript')).toBe(
      'module-typescript',
    );
    expect(bufferFormat(url(untyped, 'c.ts'), esm, 'commonjs-typescript')).toBe(
      'module-typescript',
    );
    expect(bufferFormat(url(untyped, 'c.ts'), 'const = ;', 'commonjs-typescript')).toBe(
      'commonjs-typescript',
    );
    expect(bufferFormat(url(untyped, 'c.ts'), esm, 'json')).toBe('json');
  });

  it('serves unsaved texts in place of the files, keeping their lines', () => {
    const root = projectWith({
      'a.vc.ts': "export const value = 'disk';\n",
      'helper.ts': "export const helper = 'disk';\n",
      'other.vc.mts': "export const other = 'disk';\n",
      'package.json': '{"type":"module"}\n',
    });
    const buffers = {
      'a.vc.ts': [
        "import { helper } from './helper.ts';",
        'interface Shape { readonly a: string }',
        "const shape: Shape = { a: 'buffer' };",
        'export const value: string = `${shape.a} ${helper}`;',
        'export const where = (): string => String(new Error().stack).split("\\n")[1] ?? "";',
      ].join('\n'),
      'helper.ts': "export const helper: string = 'unsaved';\n",
      'other.vc.mts': 'export const other: number = 1;\n',
    };
    const script = `
      const { serveBuffers } = await import(${JSON.stringify(BUFFERS)});
      serveBuffers(process.cwd(), ${JSON.stringify(buffers)});
      const a = await import('./a.vc.ts');
      const other = await import('./other.vc.mts');
      console.log(JSON.stringify({ value: a.value, where: a.where(), other: other.other }));
    `;
    const child = spawnSync(process.execPath, ['--input-type=module', '-e', script], {
      cwd: root,
      encoding: 'utf8',
    });
    expect(child.stderr).toBe('');
    const out = JSON.parse(child.stdout) as { value: string; where: string; other: number };
    expect(out.value).toBe('buffer unsaved');
    expect(out.where).toContain(`${pathToFileURL(join(root, 'a.vc.ts')).href}:5:`);
    expect(out.other).toBe(1);
  });
});
