/**
 * A real tsserver loads the built plugin from a scratch project's tsconfig and shows vc
 * diagnostics from the SDK's built `diagnose` (D1879): against `fake-vc.mjs` always, and against
 * a real `vc` with VC_E2E=1 and VIBRANIUM_BIN set, with the 1 s budget.
 */
import { type ChildProcess, spawn, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterEach, describe, expect, it } from 'vitest';
import { runDiagnose, sdkScript } from '../src/worker/index.js';

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const SDK_DIST = here('../../typescript/dist');
const FAKE = here('../../typescript/test/fixtures/fake-vc.mjs');
const PLUGIN = here('..');
const EXAMPLES = here('../../../site/src/examples');
const TSSERVER = join(dirname(createRequire(import.meta.url).resolve('typescript')), 'tsserver.js');

/**
 * A scratch project with the built plugin linked in, and an SDK package inside the root (as
 * `vc build` requires) that re-exports the built SDK, so modules and `diagnose` share it.
 */
function projectWith(files: Readonly<Record<string, string>>, from?: string): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-tsserver-')));
  if (from) cpSync(from, root, { recursive: true });
  const sdk = 'node_modules/@v007m/vibranium-sdk';
  const all: Record<string, string> = {
    'vibranium.config.yaml': 'name: scratch\n',
    'package.json': '{"type":"module"}\n',
    'tsconfig.json': JSON.stringify({
      compilerOptions: {
        strict: true,
        noEmit: true,
        module: 'nodenext',
        plugins: [{ name: '@v007m/vibranium-ts-plugin', debounce: 50 }],
      },
    }),
    [`${sdk}/package.json`]: JSON.stringify({
      name: '@v007m/vibranium-sdk',
      type: 'module',
      bin: { 'vibranium-sdk': './cli.js' },
      exports: { '.': { types: './index.d.ts', import: './index.js' } },
    }),
    [`${sdk}/index.js`]: `export * from ${JSON.stringify(join(SDK_DIST, 'index.js'))};\n`,
    [`${sdk}/index.d.ts`]: `export * from ${JSON.stringify(join(SDK_DIST, 'index.js'))};\n`,
    [`${sdk}/cli.js`]: `import ${JSON.stringify(join(SDK_DIST, 'cli.js'))};\n`,
    ...files,
  };
  for (const [path, text] of Object.entries(all)) {
    if (from && path === 'vibranium.config.yaml') continue;
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  symlinkSync(PLUGIN, join(root, 'node_modules/@v007m/vibranium-ts-plugin'));
  return root;
}

interface Diag {
  readonly start: { readonly line: number; readonly offset: number };
  readonly end: { readonly line: number; readonly offset: number };
  readonly text: string;
  readonly code: number;
  readonly category: string;
  readonly source?: string;
}

/** tsserver over its stdio protocol, keeping each file's latest `semanticDiag`. */
class Tsserver {
  readonly #child: ChildProcess;
  readonly latest = new Map<string, Diag[]>();
  #seq = 0;
  #pending = Buffer.alloc(0);
  readonly #answers = new Map<number, (body: unknown) => void>();

  constructor(root: string, bin: string) {
    const args = [TSSERVER, '--pluginProbeLocations', root, '--disableAutomaticTypingAcquisition'];
    this.#child = spawn(process.execPath, args, {
      cwd: root,
      env: { ...process.env, VIBRANIUM_BIN: bin },
      stdio: ['pipe', 'pipe', 'ignore'],
    });
    this.#child.stdout?.on('data', (chunk: Buffer) => this.#read(chunk));
  }

  #read(chunk: Buffer): void {
    this.#pending = Buffer.concat([this.#pending, chunk]);
    for (;;) {
      const header = /Content-Length: (\d+)\r\n\r\n/.exec(this.#pending.toString('latin1'));
      if (!header) return;
      const start = header.index + header[0].length;
      const end = start + Number(header[1]);
      if (this.#pending.length < end) return;
      const message = JSON.parse(this.#pending.subarray(start, end).toString('utf8')) as {
        event?: string;
        type?: string;
        request_seq?: number;
        body?: { file: string; diagnostics: Diag[] };
      };
      this.#pending = this.#pending.subarray(end);
      if (message.type === 'response' && message.request_seq !== undefined) {
        this.#answers.get(message.request_seq)?.(message.body);
      }
      if (message.event === 'semanticDiag' && message.body) {
        this.latest.set(message.body.file, message.body.diagnostics);
      }
    }
  }

  send(command: string, args: unknown): number {
    const request = { seq: (this.#seq += 1), type: 'request', command, arguments: args };
    this.#child.stdin?.write(`${JSON.stringify(request)}\n`);
    return request.seq;
  }

  /** Sends a request and gives its response's body. */
  request(command: string, args: unknown): Promise<unknown> {
    return new Promise((resolve) => this.#answers.set(this.send(command, args), resolve));
  }

  /** Asks for `file`'s diagnostics until its vc ones pass `done`. */
  async until(file: string, done: (vc: Diag[]) => boolean): Promise<Diag[]> {
    for (let tries = 0; tries < 300; tries += 1) {
      const vc = this.latest.get(file)?.filter((diag) => diag.source === 'vc');
      if (vc && done(vc)) return vc;
      if (tries % 20 === 0) this.send('geterr', { files: [file], delay: 0 });
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    throw new Error(
      `vc diagnostics on ${file} never settled: ${JSON.stringify(this.latest.get(file))}`,
    );
  }

  /** The first vc diagnostic of `file`, once there is one. */
  async vcDiagnostic(file: string): Promise<Diag> {
    const [first] = await this.until(file, (vc) => vc.length > 0);
    return first as Diag;
  }

  close(): void {
    this.#child.kill();
  }
}

const BROKEN = `import { test, testFile } from '@v007m/vibranium-sdk';

export const broken = testFile('Broken').tests(
  test('callsNothing').call('BROKEN'),
);
`;

const servers: Tsserver[] = [];
afterEach(() => {
  for (const server of servers.splice(0)) server.close();
});

const open = (root: string, path: string, bin: string): Tsserver => {
  const server = new Tsserver(root, bin);
  servers.push(server);
  server.send('open', { file: join(root, path), projectRootPath: root });
  return server;
};

describe('in a real tsserver', () => {
  it('shows the diagnostic at the builder call, and follows unsaved edits', async () => {
    const root = projectWith({ 'services/users/broken.vc.ts': BROKEN });
    const file = join(root, 'services/users/broken.vc.ts');
    const server = open(root, 'services/users/broken.vc.ts', FAKE);
    const shown = await server.vcDiagnostic(file);
    const offset = BROKEN.split('\n')[3]?.indexOf("call('BROKEN')") ?? -1;
    expect(shown).toMatchObject({
      start: { line: 4, offset: offset + 1 },
      end: { line: 4, offset: offset + 1 + "call('BROKEN')".length },
      code: 902001,
      category: 'error',
    });
    expect(shown.text).toMatch(/^V2001 unknown api BROKEN\n/);
    const fixes = await server.request('getCodeFixes', {
      file,
      startLine: shown.start.line,
      startOffset: shown.start.offset,
      endLine: shown.end.line,
      endOffset: shown.end.offset,
      errorCodes: [902001],
    });
    expect(fixes).toEqual([
      expect.objectContaining({
        fixName: 'vibranium',
        description: 'vc: use users#get',
        changes: [
          {
            fileName: file,
            textChanges: [
              {
                start: { line: 4, offset: offset + 1 + "call('".length - 1 },
                end: { line: 4, offset: offset + 1 + "call('BROKEN'".length },
                newText: "'users#get'",
              },
            ],
          },
        ],
      }),
    ]);

    // VS Code asks once, with no file, and tsserver answers that from TypeScript's own list, so
    // the plugin's codes never count as fixable there: VS Code takes the fix as a refactor.
    const supported = (await server.request('getSupportedCodeFixes', null)) as string[];
    expect(supported).not.toContain('902001');
    const span = {
      file,
      startLine: shown.start.line,
      startOffset: shown.start.offset + 1,
      endLine: shown.start.line,
      endOffset: shown.start.offset + 1,
    };
    const refactors = (await server.request('getApplicableRefactors', {
      ...span,
      triggerReason: 'implicit',
      includeInteractiveActions: true,
    })) as { name: string; actions: { name: string; description: string; kind?: string }[] }[];
    const vc = refactors.find((refactor) => refactor.name === 'vibranium');
    expect(vc?.actions).toEqual([
      expect.objectContaining({
        description: 'vc: use users#get',
        kind: 'refactor.rewrite.vibranium',
      }),
    ]);
    const edits = (await server.request('getEditsForRefactor', {
      ...span,
      refactor: 'vibranium',
      action: vc?.actions[0]?.name,
    })) as { edits: { fileName: string; textChanges: { newText: string }[] }[] };
    expect(edits.edits).toEqual([
      { fileName: file, textChanges: [expect.objectContaining({ newText: "'users#get'" })] },
    ]);

    server.send('change', {
      file,
      line: 3,
      offset: 1,
      endLine: 3,
      endOffset: 1,
      insertString: '\n',
    });
    const [moved] = await server.until(file, (vc) => vc[0]?.start.line === 5);
    expect(moved?.start).toEqual({ line: 5, offset: offset + 1 });

    const at = offset + "call('".length + 1;
    const edit = { file, line: 5, offset: at, endLine: 5, endOffset: at + 'BROKEN'.length };
    server.send('change', { ...edit, insertString: 'users#get' });
    expect(await server.until(file, (vc) => vc.length === 0)).toEqual([]);
  });
});

describe('the built diagnose', () => {
  it('resolves `./worker` from an ES module, as the LSP imports it', () => {
    const child = spawnSync(
      process.execPath,
      [
        '--input-type=module',
        '-e',
        "const m = await import('@v007m/vibranium-ts-plugin/worker'); console.log(typeof m.DiagnoseWorker);",
      ],
      { cwd: PLUGIN, encoding: 'utf8' },
    );
    expect(child.stderr).toBe('');
    expect(child.stdout.trim()).toBe('function');
  });

  it('exits once it has answered, on a line of its own, though a module leaves a timer and half a line', () => {
    const lingers = `${BROKEN}setInterval(() => undefined, 1000);\nprocess.stdout.write('no newline');\n`;
    const root = projectWith({ 'services/users/broken.vc.ts': lingers });
    const started = performance.now();
    const child = spawnSync(process.execPath, [sdkScript(root), 'diagnose'], {
      cwd: root,
      input: '{"buffers":{}}',
      encoding: 'utf8',
      timeout: 20_000,
      env: { ...process.env, VIBRANIUM_BIN: FAKE },
    });
    expect(child.signal).toBeNull();
    expect(child.status).toBe(0);
    expect(child.stdout).toMatch(/^no newline\nvibranium-diagnostics .*"code":"V2001"/m);
    expect(performance.now() - started).toBeLessThan(10_000);
  });
});

describe.skipIf(!process.env['VC_E2E'])('against vc', () => {
  const bin = process.env['VIBRANIUM_BIN'] ?? '';
  const TYPO = `import { status, test, testFile } from '@v007m/vibranium-sdk';

export const editor = testFile('Editor').tests(
  test('createsUser').call('users#craete').expect(status(201)),
);
`;

  it("shows vc's own diagnostic at the call in the guide's example project", async () => {
    const root = projectWith({ 'services/users/editor.vc.ts': TYPO }, EXAMPLES);
    const file = join(root, 'services/users/editor.vc.ts');
    const shown = await open(root, 'services/users/editor.vc.ts', bin).vcDiagnostic(file);
    expect(shown.text).toMatch(/^V2\d{3} /);
    expect(shown.start.line).toBe(4);
  });

  it('answers diagnose within 1 s', async () => {
    const root = projectWith({ 'services/users/editor.vc.ts': TYPO }, EXAMPLES);
    const request = {
      node: process.execPath,
      script: sdkScript(root),
      root,
      buffers: {},
      timeoutMs: 10_000,
    };
    await runDiagnose(request);
    const started = performance.now();
    const answer = await runDiagnose(request);
    const took = performance.now() - started;
    expect(answer).toHaveProperty('diagnostics');
    expect(took).toBeLessThan(1_000);
  });
});
