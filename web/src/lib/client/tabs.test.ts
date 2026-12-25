import { describe, expect, it } from 'vitest';
import { credentialHeader, TabStore, workspaceOf, type KeptTabs, type TabStorage } from './tabs.ts';

function memory(): TabStorage & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return {
    data,
    getItem: (key) => data.get(key) ?? null,
    setItem: (key, value) => void data.set(key, value),
  };
}

const kept: KeptTabs = {
  active: 1,
  tabs: [
    { kind: 'api', api: 'users#list' },
    {
      kind: 'scratch',
      title: 'GET /me',
      type: 'http',
      method: 'GET',
      url: 'https://api.test/me',
      query: [{ name: 'page', value: '2', on: true }],
      headers: [
        { name: 'Authorization', value: 'Bearer abc', on: true },
        { name: 'X-Api-Key', value: 'k-123', on: true },
        { name: 'Cookie', value: 'sid=1', on: true },
        { name: 'Accept', value: 'application/json', on: false },
      ],
      body: '',
      bodyMode: 'form',
      form: [
        { name: 'user', value: 'ada', on: true },
        { name: 'password', value: 'hunter2', on: true },
      ],
      gqlQuery: '',
      gqlVariables: '',
      auth: 'svc',
    },
  ],
};

describe('kept tabs (D1691)', () => {
  it('names credential headers by their name', () => {
    for (const name of [
      'authorization',
      'Cookie',
      'proxy-authorization',
      'x-auth-token',
      'api_key',
      'X-Secret',
      'password',
    ])
      expect(credentialHeader(name), name).toBe(true);
    for (const name of ['accept', 'content-type', 'x-trace'])
      expect(credentialHeader(name), name).toBe(false);
  });

  it('keeps a workspace’s tabs without a credential header value', () => {
    const storage = memory();
    const store = new TabStore(storage, 'scratchpad');
    store.write(kept);
    expect(store.key).toBe('vc.client.tabs:scratchpad');
    const raw = storage.data.get('vc.client.tabs:scratchpad') ?? '';
    expect(raw).not.toContain('Bearer abc');
    expect(raw).not.toContain('k-123');
    expect(raw).not.toContain('sid=1');
    expect(raw).not.toContain('hunter2');
    const back = store.read();
    expect(back?.active).toBe(1);
    expect(back?.tabs[0]).toEqual({ kind: 'api', api: 'users#list' });
    const scratch = back?.tabs[1];
    expect(
      scratch?.kind === 'scratch' && scratch.headers.map((row) => [row.name, row.value, row.on]),
    ).toEqual([
      ['Authorization', '', true],
      ['X-Api-Key', '', true],
      ['Cookie', '', true],
      ['Accept', 'application/json', false],
    ]);
    expect(scratch?.kind === 'scratch' && [scratch.bodyMode, scratch.auth]).toEqual([
      'form',
      'svc',
    ]);
    expect(scratch?.kind === 'scratch' && scratch.form.map((row) => row.value)).toEqual([
      'ada',
      '',
    ]);
  });

  it('reads junk, a credential slipped in by hand, or no storage as safe', () => {
    const storage = memory();
    const store = new TabStore(storage, 'w');
    storage.data.set(store.key, '{not json');
    expect(store.read()).toBeUndefined();
    storage.data.set(
      store.key,
      JSON.stringify({
        tabs: [{ kind: 'bad' }, { kind: 'scratch', headers: [{ name: 'cookie', value: 'x' }] }],
      }),
    );
    const read = store.read();
    expect(read?.tabs).toHaveLength(1);
    const tab = read?.tabs[0];
    expect(tab?.kind === 'scratch' && [tab.method, tab.title, tab.headers[0]?.value]).toEqual([
      'GET',
      'Untitled request',
      '',
    ]);
    expect(new TabStore(undefined, 'w').read()).toBeUndefined();
  });

  it('keys the Scratch Pad and each project apart', () => {
    expect(workspaceOf({ scratchpad: true, name: 'Scratch Pad' })).toBe('scratchpad');
    const shop = workspaceOf({ scratchpad: false, name: 'shop' });
    expect(shop).toMatch(/^project-[0-9a-f]+$/);
    expect(workspaceOf({ scratchpad: false, name: 'shop' })).toBe(shop);
    expect(workspaceOf({ scratchpad: false, name: 'pay' })).not.toBe(shop);
  });
});
