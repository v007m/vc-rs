import { mkdirSync, mkdtempSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  type NodeHost,
  chooseNode,
  projectRoot,
  recentEnough,
  runDiagnose,
  sdkScript,
  versionOf,
} from '../src/worker/index.js';
import { scratchRoot } from './harness.js';

/** A `vibranium-sdk` bin that runs `body` with the parsed stdin as `input`. */
function scriptRoot(body: string): { root: string; script: string } {
  const root = scratchRoot({
    'node_modules/@v007m/vibranium-sdk/cli.js': `let text = '';
process.stdin.on('data', (chunk) => (text += chunk));
process.stdin.on('end', () => { const input = JSON.parse(text); ${body} });
`,
  });
  return { root, script: sdkScript(root) };
}

const check = (root: string, script: string, timeoutMs = 10_000, signal?: AbortSignal) =>
  runDiagnose({
    node: process.execPath,
    script,
    root,
    buffers: { 'a.vc.ts': 'x' },
    timeoutMs,
    ...(signal ? { signal } : {}),
  });

describe('running vibranium-sdk diagnose', () => {
  it('sends the buffers on stdin and reads the prefixed answer line', async () => {
    const { root, script } = scriptRoot(`
      console.log('module output');
      const message = JSON.stringify({ argv: process.argv.slice(2), buffers: input.buffers });
      console.log('vibranium-diagnostics ' + JSON.stringify({
        root: process.cwd(), diagnostics: [{ code: 'V0', severity: 'info', message }],
      }));`);
    const answer = await check(root, script);
    if (!('diagnostics' in answer)) throw new Error(answer.error);
    expect(answer.root).toBe(root);
    expect(JSON.parse(answer.diagnostics[0]?.message ?? '')).toEqual({
      argv: ['diagnose'],
      buffers: { 'a.vc.ts': 'x' },
    });
  });

  it('takes the answer line at once, and says why when there is none, a bad one, or it runs too long', async () => {
    const exits = scriptRoot(`console.error('no sidecar'); process.exit(3);`);
    expect(await check(exits.root, exits.script)).toEqual({
      root: exits.root,
      error: 'vibranium-sdk diagnose exited 3: no sidecar',
    });
    const garbled = scriptRoot(`console.log('vibranium-diagnostics {');`);
    expect(await check(garbled.root, garbled.script)).toMatchObject({ error: /not JSON/ });
    const lingers = scriptRoot(`
      setInterval(() => undefined, 1000);
      console.log('vibranium-diagnostics ' + JSON.stringify({ root: process.cwd(), diagnostics: [] }));`);
    const started = performance.now();
    expect(await check(lingers.root, lingers.script, 5_000)).toEqual({
      root: lingers.root,
      diagnostics: [],
    });
    expect(performance.now() - started).toBeLessThan(4_000);
    const hangs = scriptRoot('setInterval(() => undefined, 1000);');
    expect(await check(hangs.root, hangs.script, 200)).toEqual({
      root: hangs.root,
      error: 'vibranium-sdk diagnose ran past 200 ms',
    });
    const cancelled = new AbortController();
    const pending = check(hangs.root, hangs.script, 10_000, cancelled.signal);
    cancelled.abort();
    expect(await pending).toEqual({ root: hangs.root, error: 'the check was cancelled' });
  });

  it('finds the answer after output a module left without a newline', async () => {
    const glued = scriptRoot(
      `process.stdout.write('half a line' + 'vibranium-diagnostics ' + JSON.stringify({ root: process.cwd(), diagnostics: [] }) + '\\n');`,
    );
    expect(await check(glued.root, glued.script)).toEqual({ root: glued.root, diagnostics: [] });
  });

  it('reads an older or newer answer: missing lists are empty, any other shape a failed check', async () => {
    const answer = (diagnostics: unknown) =>
      `console.log('vibranium-diagnostics ' + JSON.stringify({ root: process.cwd(), diagnostics: ${JSON.stringify(diagnostics)} }));`;
    const lean = {
      code: 'V2001',
      severity: 'error',
      message: 'unknown api',
      site: { file: '/x.vc.ts', line: 1, column: 2 },
    };
    const older = scriptRoot(answer([lean]));
    expect(await check(older.root, older.script)).toEqual({
      root: older.root,
      diagnostics: [{ ...lean, text: '', secondary: [], notes: [], help: [], fixes: [] }],
    });
    for (const bad of [
      'x',
      [{ ...lean, severity: 'fatal' }],
      [{ ...lean, help: 'one' }],
      [{ ...lean, site: { file: 1 } }],
    ]) {
      const odd = scriptRoot(answer(bad));
      expect(await check(odd.root, odd.script)).toMatchObject({
        error: /^vibranium-sdk diagnose answered in a shape this plugin does not read: /,
      });
    }
  });

  it('says so when Node cannot start', async () => {
    const { root, script } = scriptRoot('');
    const answer = await runDiagnose({
      node: join(root, 'no-node'),
      script,
      root,
      buffers: {},
      timeoutMs: 5_000,
    });
    expect(answer).toMatchObject({ error: /^cannot run / });
  });
});

describe('choosing Node', () => {
  const host = (extra: Partial<NodeHost>): NodeHost => ({
    execPath: '/self/node',
    version: 'v24.1.0',
    electron: false,
    path: undefined,
    windows: false,
    versionOf: () => undefined,
    ...extra,
  });

  it('reads 22.18 as the oldest that fits', () => {
    expect(['v22.18.0', 'v22.19.1', 'v23.0.0', 'v26.13.0\n'].map(recentEnough)).toEqual([
      true,
      true,
      true,
      true,
    ]);
    expect(['v22.17.9', 'v20.19.0', 'nonsense', ''].map(recentEnough)).toEqual([
      false,
      false,
      false,
      false,
    ]);
    expect(recentEnough(versionOf(process.execPath) ?? '')).toBe(true);
  });

  it('takes the option, else this Node, else a fitting node on PATH, never Electron', () => {
    const dir = realpathSync(mkdtempSync(join(tmpdir(), 'vc-node-')));
    const [old, fits] = [join(dir, 'old'), join(dir, 'fits')];
    for (const sub of [old, fits]) {
      mkdirSync(sub);
      writeFileSync(join(sub, 'node'), '');
    }
    const versions: Record<string, string> = {
      '/opt/node': 'v22.18.0',
      [join(old, 'node')]: 'v20.0.0',
      [join(fits, 'node')]: 'v22.20.0',
    };
    const versionOf = (node: string) => versions[node];
    expect(chooseNode('/opt/node', host({ versionOf }))).toBe('/opt/node');
    expect(chooseNode('/opt/old', host({ versionOf }))).toBeUndefined();
    expect(chooseNode(undefined, host({ versionOf }))).toBe('/self/node');
    const path = [join(dir, 'none'), old, fits].join(process.platform === 'win32' ? ';' : ':');
    expect(chooseNode(undefined, host({ electron: true, path, versionOf }))).toBe(
      join(fits, 'node'),
    );
    expect(
      chooseNode(undefined, host({ version: 'v20.1.0', path: old, versionOf })),
    ).toBeUndefined();
  });
});

describe("finding the project's SDK", () => {
  it('finds the nearest config at or above a folder', () => {
    const root = scratchRoot({ 'packages/api/tsconfig.json': '{}' });
    expect(projectRoot(join(root, 'packages/api'))).toBe(root);
    expect(projectRoot(root)).toBe(root);
    expect(projectRoot(realpathSync(mkdtempSync(join(tmpdir(), 'vc-bare-'))))).toBeUndefined();
  });

  it("runs only the root's own SDK bin, as vc build does", () => {
    const root = scratchRoot();
    expect(sdkScript(root)).toBe(join(root, 'node_modules/@v007m/vibranium-sdk/cli.js'));

    const bare = realpathSync(mkdtempSync(join(tmpdir(), 'vc-sdk-')));
    expect(() => sdkScript(bare)).toThrow('@v007m/vibranium-sdk is not installed');

    const linked = realpathSync(mkdtempSync(join(tmpdir(), 'vc-sdk-')));
    mkdirSync(join(linked, 'node_modules/@v007m'), { recursive: true });
    symlinkSync(
      join(root, 'node_modules/@v007m/vibranium-sdk'),
      join(linked, 'node_modules/@v007m/vibranium-sdk'),
    );
    expect(() => sdkScript(linked)).toThrow('resolves to a folder outside the project');

    const escapes = scratchRoot({
      'node_modules/@v007m/vibranium-sdk/package.json': '{"bin":{"vibranium-sdk":"../../../x.js"}}',
      'x.js': '',
    });
    expect(() => sdkScript(escapes)).toThrow('the `vibranium-sdk` bin leads outside');

    const missing = scratchRoot({
      'node_modules/@v007m/vibranium-sdk/package.json': '{"bin":{"vibranium-sdk":"gone.js"}}',
    });
    expect(() => sdkScript(missing)).toThrow('the `vibranium-sdk` bin is missing');

    const unreadable = scratchRoot({ 'node_modules/@v007m/vibranium-sdk/package.json': '{' });
    expect(() => sdkScript(unreadable)).toThrow('has no readable package.json');
  });
});
