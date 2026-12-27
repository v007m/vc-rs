import { Code, ConnectError } from '@connectrpc/connect';
import { describe, expect, it, vi } from 'vitest';
import { fakeEngine } from '#lib/testing/engine.ts';
import { cellKey } from './envGrid.ts';
import { EnvManager, envFilesPort, type EnvFilesPort } from './envManager.svelte.ts';

const values = [
  { key: 'vars.baseUrl', layers: [{ value: 'http://localhost', source: 'vibranium.config.yaml' }] },
];

type Edit = (request: unknown) => { diff: string; digest: string; written: boolean };

function engine(editFile = vi.fn<Edit>(() => ({ diff: '', digest: 'd2', written: true }))) {
  const explainConfig = vi.fn<(request: unknown) => { values: typeof values; notices: string[] }>(
    () => ({
      values,
      notices: [],
    }),
  );
  const client = fakeEngine({
    getProject: () => ({ profiles: ['dev', 'staging'] }),
    explainConfig,
    readFile: () => ({ text: 'vars: {}', digest: 'd1' }),
    editFile,
  });
  return { client, explainConfig, editFile };
}

describe('envFilesPort', () => {
  it('opens the grid explained under every profile, with the file’s digest', async () => {
    const { client, explainConfig } = engine();
    const { grid, digest } = await envFilesPort(client).open();
    expect(explainConfig.mock.calls[0]?.[0]).toMatchObject({ profiles: ['dev', 'staging'] });
    expect(grid.columns.map((c) => c.id)).toEqual(['', 'dev', 'staging']);
    expect(grid.cells[cellKey('baseUrl', 'base')]).toBe('http://localhost');
    expect(digest).toBe('d1');
  });

  it('writes pointer edits over the digest it read', async () => {
    const { client, editFile } = engine();
    await envFilesPort(client).save([{ pointer: '/vars/a', op: 'set', value: 'b' }], 'd1');
    expect(editFile.mock.calls[0]?.[0]).toMatchObject({
      path: 'vibranium.config.yaml',
      digest: 'd1',
      write: true,
      edits: [{ pointer: '/vars/a', valueJson: '"b"' }],
    });
  });
});

describe('EnvManager', () => {
  it('loads, tracks edits and saves them, then counts them gone', async () => {
    const { client } = engine();
    const manager = new EnvManager(envFilesPort(client));
    await manager.open();
    expect(manager.state).toBe('idle');
    expect(manager.edits).toEqual([]);
    if (manager.draft) manager.draft.cells[cellKey('baseUrl', '#0')] = 'http://dev';
    expect(manager.edits).toEqual([
      { pointer: '/profiles/0/vars/baseUrl', op: 'set', value: 'http://dev' },
    ]);
    expect(await manager.save()).toBe(true);
    expect(manager.saved?.written).toBe(true);
    expect(manager.edits).toEqual([]);
  });

  it('adds an environment and a variable, and will not save a nameless one', async () => {
    const { client } = engine();
    const manager = new EnvManager(envFilesPort(client));
    await manager.open();
    manager.addEnvironment();
    expect(manager.problem).toBe('Name the new environment.');
    manager.rename('+3', 'qa');
    manager.rename('#0', 'local');
    expect(manager.draft?.columns.map((c) => c.id)).toEqual(['', 'local', 'staging', 'qa']);
    manager.rename('+3', '');
    expect(await manager.save()).toBe(false);
    expect(manager.addVariable('bad name')).toBe('Use letters, digits and _, such as ordersUrl.');
    expect(manager.addVariable('ordersUrl')).toBeUndefined();
    expect(manager.draft?.vars).toEqual(['baseUrl', 'ordersUrl']);
  });

  it('shows a conflict when the file changed on disk, and an error otherwise', async () => {
    const raced = vi.fn<Edit>(() => {
      throw new ConnectError('changed', Code.Aborted);
    });
    const port: EnvFilesPort = envFilesPort(engine(raced).client);
    const manager = new EnvManager(port);
    await manager.open();
    if (manager.draft) manager.draft.cells[cellKey('baseUrl', 'base')] = 'x';
    expect(await manager.save()).toBe(false);
    expect(manager.state).toBe('conflict');
    const broken = new EnvManager({
      open: () => Promise.reject(new ConnectError('project has errors')),
      save: port.save,
    });
    await broken.open();
    expect(broken.error).toBe('project has errors');
  });
});
