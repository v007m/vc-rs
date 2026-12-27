import { Code, ConnectError } from '@connectrpc/connect';
import { describe, expect, it, vi } from 'vitest';
import { fakeEngine } from '#lib/testing/engine.ts';
import {
  lifetimeLine,
  removedLine,
  ScratchSecrets,
  scratchSecretsPort,
  type ScratchSecretsPort,
} from './scratchSecrets.svelte.ts';

function engine() {
  const setSecret = vi.fn<(request: { name: string; value: string }) => object>(() => ({}));
  const removeSecrets = vi.fn<(request: { names: string[]; all: boolean }) => object>(
    (request) => ({
      removed: request.all ? ['A', 'B'] : request.names.filter((n) => n !== 'USED'),
      kept: request.names.filter((n) => n === 'USED'),
    }),
  );
  const client = fakeEngine({
    listScratchpadSecrets: () => ({
      secrets: [
        { name: 'API_KEY', stored: true },
        { name: 'USED', stored: false },
      ],
      lifetime: 'on Linux the kernel keyring keeps a value for the login session only',
    }),
    setSecret,
    removeSecrets,
  });
  return { client, setSecret, removeSecrets };
}

describe('scratchSecretsPort', () => {
  it('lists by name, sets a value and removes by name or all', async () => {
    const { client, setSecret, removeSecrets } = engine();
    const port = scratchSecretsPort(client);
    expect(await port.list()).toEqual({
      entries: [
        { name: 'API_KEY', stored: true },
        { name: 'USED', stored: false },
      ],
      lifetime: 'on Linux the kernel keyring keeps a value for the login session only',
    });
    await port.set('API_KEY', 'v');
    expect(setSecret.mock.calls[0]?.[0]).toMatchObject({ name: 'API_KEY', value: 'v' });
    expect(await port.remove(['USED'])).toEqual({ removed: [], kept: ['USED'] });
    expect(await port.remove('all')).toEqual({ removed: ['A', 'B'], kept: [] });
    expect(removeSecrets.mock.calls[1]?.[0]).toMatchObject({ names: [], all: true });
  });
});

function fake(over: Partial<ScratchSecretsPort> = {}): ScratchSecretsPort {
  return {
    list: vi.fn(async () => ({ entries: [{ name: 'API_KEY', stored: true }], lifetime: '' })),
    set: vi.fn(async () => {}),
    remove: vi.fn(async () => ({ removed: ['API_KEY'], kept: [] })),
    ...over,
  };
}

describe('ScratchSecrets', () => {
  it('loads the names, replaces a value and lists again, never keeping the value', async () => {
    const port = fake();
    const secrets = new ScratchSecrets(port);
    await secrets.load();
    expect(secrets.entries).toEqual([{ name: 'API_KEY', stored: true }]);
    expect(secrets.lifetime).toBe('');
    expect(await secrets.store('API_KEY', 's3cr3t')).toBe(true);
    expect(port.set).toHaveBeenCalledWith('API_KEY', 's3cr3t');
    expect(port.list).toHaveBeenCalledTimes(2);
    expect(secrets.notice).toBe('Stored API_KEY.');
    expect(JSON.stringify(secrets)).not.toContain('s3cr3t');
  });

  it('says what a delete did, names kept for saved requests included', async () => {
    const secrets = new ScratchSecrets(
      fake({ remove: vi.fn(async () => ({ removed: ['A'], kept: ['USED'] })) }),
    );
    await secrets.remove(['A', 'USED']);
    expect(secrets.notice).toBe(
      'Deleted A. The value of USED is deleted; its name stays, since a saved request uses it.',
    );
    await secrets.removeAll();
    expect(secrets.state).toBe('idle');
  });

  it('keeps the engine’s reason when it refuses, and returns false from store', async () => {
    const secrets = new ScratchSecrets(
      fake({
        set: vi.fn(async () => {
          throw new ConnectError('not an identifier', Code.InvalidArgument);
        }),
      }),
    );
    expect(await secrets.store('1x', 'v')).toBe(false);
    expect(secrets.error).toBe('not an identifier');
    expect(secrets.notice).toBeUndefined();
  });
});

describe('lifetimeLine', () => {
  it('is the lifetime as a sentence, and nothing when there is none', () => {
    expect(lifetimeLine('on Linux a value lasts for the login session')).toBe(
      'On Linux a value lasts for the login session.',
    );
    expect(lifetimeLine('')).toBe('');
  });
});

describe('removedLine', () => {
  it('names what went, what stayed, or that nothing did', () => {
    expect(removedLine({ removed: ['A', 'B'], kept: [] })).toBe('Deleted A, B.');
    expect(removedLine({ removed: [], kept: [] })).toBe('Nothing to delete.');
  });
});
