/**
 * The built `vibranium-ts-lsp --stdio` over its protocol, in a scratch project whose SDK package
 * re-exports the built SDK and talks to `fake-vc.mjs` (D1879, D1880).
 */
import { type ChildProcess, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { type CodeAction, type Diagnostic } from 'vscode-languageserver';
import { afterEach, describe, expect, it } from 'vitest';

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const SDK_DIST = here('../../typescript/dist');
const FAKE = here('../../typescript/test/fixtures/fake-vc.mjs');
const CLI = here('../dist/cli.cjs');

/** A scratch project with an SDK package inside the root that re-exports the built SDK. */
function projectWith(files: Readonly<Record<string, string>>): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-lsp-')));
  const sdk = 'node_modules/@v007m/vibranium-sdk';
  const all: Record<string, string> = {
    'vibranium.config.yaml': 'name: scratch\n',
    'package.json': '{"type":"module"}\n',
    [`${sdk}/package.json`]: JSON.stringify({
      name: '@v007m/vibranium-sdk',
      type: 'module',
      bin: { 'vibranium-sdk': './cli.js' },
      exports: { '.': './index.js' },
    }),
    [`${sdk}/index.js`]: `export * from ${JSON.stringify(join(SDK_DIST, 'index.js'))};\n`,
    [`${sdk}/cli.js`]: `import ${JSON.stringify(join(SDK_DIST, 'cli.js'))};\n`,
    ...files,
  };
  for (const [path, text] of Object.entries(all)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  return root;
}

/** A minimal LSP client over the server's stdio. */
class Client {
  readonly #child: ChildProcess;
  readonly published = new Map<string, Diagnostic[]>();
  /** The requests the server sent the client, each answered with `null`. */
  readonly asked: { method: string; params: unknown }[] = [];
  readonly #answers = new Map<number, (result: unknown) => void>();
  #id = 0;
  #pending = Buffer.alloc(0);

  /** Server requests the client refuses with an error, as a client may refuse a watcher. */
  readonly refuse = new Set<string>();

  constructor(root: string) {
    this.#child = spawn(process.execPath, [CLI, '--stdio'], {
      cwd: root,
      env: { ...process.env, VIBRANIUM_BIN: FAKE },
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
        id?: number;
        method?: string;
        result?: unknown;
        params?: { uri: string; diagnostics: Diagnostic[] } & Record<string, unknown>;
      };
      this.#pending = this.#pending.subarray(end);
      if (message.method === 'textDocument/publishDiagnostics' && message.params) {
        this.published.set(message.params.uri, message.params.diagnostics);
      } else if (message.id !== undefined && message.method === undefined) {
        this.#answers.get(message.id)?.(message.result);
      } else if (message.id !== undefined && message.method !== undefined) {
        this.asked.push({ method: message.method, params: message.params });
        if (this.refuse.has(message.method)) {
          this.#write({ id: message.id, error: { code: -32603, message: 'refused' } });
        } else {
          this.#write({ id: message.id, result: null });
        }
      }
    }
  }

  #write(message: object): void {
    const body = JSON.stringify({ jsonrpc: '2.0', ...message });
    this.#child.stdin?.write(`Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`);
  }

  notify(method: string, params: unknown): void {
    this.#write({ method, params });
  }

  request(method: string, params: unknown): Promise<unknown> {
    const id = (this.#id += 1);
    return new Promise((resolve) => {
      this.#answers.set(id, resolve);
      this.#write({ id, method, params });
    });
  }

  /** Waits until the diagnostics published for `uri` pass `done`. */
  async until(uri: string, done: (diagnostics: Diagnostic[]) => boolean): Promise<Diagnostic[]> {
    for (let tries = 0; tries < 200; tries += 1) {
      const found = this.published.get(uri);
      if (found && done(found)) return found;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    throw new Error(
      `diagnostics for ${uri} never settled: ${JSON.stringify(this.published.get(uri))}`,
    );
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

const clients: Client[] = [];
afterEach(() => {
  for (const client of clients.splice(0)) client.close();
});

describe('vibranium-ts-lsp over stdio', () => {
  it('publishes the diagnostic at the call, offers the literal fix, and follows edits', async () => {
    const root = projectWith({ 'services/users/broken.vc.ts': BROKEN });
    const uri = pathToFileURL(join(root, 'services/users/broken.vc.ts')).href;
    const client = new Client(root);
    clients.push(client);
    const init = (await client.request('initialize', {
      processId: process.pid,
      rootUri: pathToFileURL(root).href,
      workspaceFolders: [{ uri: pathToFileURL(root).href, name: 'scratch' }],
      capabilities: { workspace: { didChangeWatchedFiles: { dynamicRegistration: true } } },
      initializationOptions: { debounce: 50 },
    })) as { capabilities: { codeActionProvider?: unknown } };
    expect(init.capabilities.codeActionProvider).toEqual({ codeActionKinds: ['quickfix'] });
    client.notify('initialized', {});
    await expect
      .poll(() => client.asked.find((asked) => asked.method === 'client/registerCapability'))
      .toMatchObject({
        params: {
          registrations: [
            {
              method: 'workspace/didChangeWatchedFiles',
              registerOptions: {
                watchers: expect.arrayContaining([{ globPattern: '**/*.{yaml,yml}' }]),
              },
            },
          ],
        },
      });
    client.notify('textDocument/didOpen', {
      textDocument: { uri, languageId: 'typescript', version: 1, text: BROKEN },
    });

    const [shown] = await client.until(uri, (found) => found.length > 0);
    const character = BROKEN.split('\n')[3]?.indexOf("call('BROKEN')") ?? -1;
    expect(shown).toMatchObject({
      range: {
        start: { line: 3, character },
        end: { line: 3, character: character + "call('BROKEN')".length },
      },
      severity: 1,
      code: 902001,
      source: 'vc',
      message: expect.stringMatching(/^V2001 unknown api BROKEN\n/),
    });

    const actions = (await client.request('textDocument/codeAction', {
      textDocument: { uri },
      range: shown?.range,
      context: { diagnostics: [shown] },
    })) as CodeAction[];
    expect(actions.map((action) => action.title)).toEqual(['vc: use users#get']);
    expect(actions[0]?.edit?.changes?.[uri]?.[0]?.newText).toBe("'users#get'");

    const fixed = BROKEN.replace("'BROKEN'", "'users#get'");
    client.notify('textDocument/didChange', {
      textDocument: { uri, version: 2 },
      contentChanges: [{ text: fixed }],
    });
    expect(await client.until(uri, (found) => found.length === 0)).toEqual([]);
    await client.request('shutdown', null);
  });

  it('keeps running when the client refuses the file watches', async () => {
    const root = projectWith({ 'services/users/broken.vc.ts': BROKEN });
    const client = new Client(root);
    clients.push(client);
    client.refuse.add('client/registerCapability');
    await client.request('initialize', {
      processId: process.pid,
      rootUri: pathToFileURL(root).href,
      workspaceFolders: [{ uri: pathToFileURL(root).href, name: 'scratch' }],
      capabilities: { workspace: { didChangeWatchedFiles: { dynamicRegistration: true } } },
      initializationOptions: { debounce: 50 },
    });
    client.notify('initialized', {});
    await expect
      .poll(() => client.asked.some((asked) => asked.method === 'client/registerCapability'))
      .toBe(true);
    await new Promise((resolve) => setTimeout(resolve, 200));
    const uri = pathToFileURL(join(root, 'services/users/broken.vc.ts')).href;
    const actions = await client.request('textDocument/codeAction', {
      textDocument: { uri },
      range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } },
      context: { diagnostics: [] },
    });
    expect(actions).toEqual([]);
    await client.request('shutdown', null);
  });
});
