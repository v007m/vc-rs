import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  credentialHeader,
  safeBody,
  safeQuery,
  safeRows,
  safeUrl,
  TabStore,
  workspaceOf,
  type KeptTabs,
  type TabStorage,
} from './tabs.ts';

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

  it('reads a last word `key` as a credential but after a data key’s word (D1797)', () => {
    for (const name of ['x-functions-key', 'X-KEY', 'xKey', 'key-'])
      expect(credentialHeader(name), name).toBe(true);
    for (const name of ['partition_key', 'Idempotency-Key', 'keyId', 'monkey', 'key-name'])
      expect(credentialHeader(name), name).toBe(false);
  });

  it('reads every name as the engine’s credential rule does (D1787)', () => {
    // vitest runs in `web/`; the engine's test reads the same file.
    const fixture = join(process.cwd(), '../crates/model/tests/fixtures/credential-names.json');
    const names = JSON.parse(readFileSync(fixture, 'utf8')) as {
      credential: string[];
      plain: string[];
    };
    expect([names.credential.length, names.plain.length]).toEqual([41, 22]);
    for (const name of names.credential) expect(credentialHeader(name), name).toBe(true);
    for (const name of names.plain) expect(credentialHeader(name), name).toBe(false);
  });

  it('keeps no value of an auth header or an auth or signature param (D1787)', () => {
    const storage = memory();
    const store = new TabStore(storage, 'w');
    const scratch = kept.tabs[1];
    if (scratch?.kind !== 'scratch') throw new Error('no scratch tab');
    const headers = [
      { name: 'X-Auth', value: 'abc123', on: true },
      { name: 'Accept', value: 'text/plain', on: true },
    ];
    const url = 'https://api.test/dl?auth=au-55f1&sig=sg-90c2&page=2';
    store.write({ active: 0, tabs: [{ ...scratch, url, headers, body: '', form: [] }] });
    const raw = storage.data.get(store.key) ?? '';
    for (const value of ['abc123', 'au-55f1', 'sg-90c2']) expect(raw).not.toContain(value);
    const back = store.read()?.tabs[0];
    expect(back?.kind === 'scratch' && back.url).toBe('https://api.test/dl?auth=&sig=&page=2');
    expect(back?.kind === 'scratch' && back.headers.map((row) => [row.name, row.value])).toEqual([
      ['X-Auth', ''],
      ['Accept', 'text/plain'],
    ]);
  });

  it('keeps a credential row whose value is only a secret reference (D1845)', () => {
    const rows = [
      { name: 'Authorization', value: '${secret.SHOP_TOKEN}', on: true },
      { name: 'X-Api-Key', value: ' ${ secret.KEY } ', on: true },
      { name: 'Authorization', value: 'Bearer ${secret.SHOP_TOKEN}', on: false },
    ];
    expect(safeRows(rows).map((row) => row.value)).toEqual([
      '${secret.SHOP_TOKEN}',
      ' ${ secret.KEY } ',
      '',
    ]);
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

  it('keeps a credential query param, in its row or the URL, by its name only (D1711)', () => {
    const storage = memory();
    const store = new TabStore(storage, 'w');
    const scratch = kept.tabs[1];
    if (scratch?.kind !== 'scratch') throw new Error('no scratch tab');
    const query = [
      { name: 'api_key', value: 'k-live-51Hx9', on: true },
      { name: 'page', value: '2', on: true },
    ];
    const url = 'https://ada:pw-77e1@api.test/me?access_token=at-9f2c&page=2#top';
    store.write({ active: 0, tabs: [{ ...scratch, url, query }] });
    const raw = storage.data.get(store.key) ?? '';
    expect(raw).not.toContain('k-live-51Hx9');
    expect(raw).not.toContain('at-9f2c');
    expect(raw).not.toContain('pw-77e1');
    const back = store.read()?.tabs[0];
    expect(back?.kind === 'scratch' && back.url).toBe(
      'https://api.test/me?access_token=&page=2#top',
    );
    expect(back?.kind === 'scratch' && back.query.map((row) => [row.name, row.value])).toEqual([
      ['api_key', ''],
      ['page', '2'],
    ]);
  });

  it('keeps a GraphQL argument named like a credential with an empty literal (D1800)', () => {
    const storage = memory();
    const store = new TabStore(storage, 'w');
    const scratch = kept.tabs[1];
    if (scratch?.kind !== 'scratch') throw new Error('no scratch tab');
    const gqlQuery =
      'mutation { login(username: "a", password: "hunter2", apiKey: "sk_live_x", pin: 4) { token } }';
    store.write({ active: 0, tabs: [{ ...scratch, gqlQuery }] });
    const raw = storage.data.get(store.key) ?? '';
    for (const value of ['hunter2', 'sk_live_x']) expect(raw).not.toContain(value);
    const back = store.read()?.tabs[0];
    expect(back?.kind === 'scratch' && back.gqlQuery).toBe(
      'mutation { login(username: "a", password: "", apiKey: "", pin: 4) { token } }',
    );
    storage.data.set(store.key, JSON.stringify({ tabs: [{ kind: 'scratch', gqlQuery }] }));
    const read = store.read()?.tabs[0];
    expect(read?.kind === 'scratch' && read.gqlQuery).not.toContain('hunter2');
  });

  it('empties only the literals of credential-named arguments and input fields', () => {
    expect(safeQuery('{ login(username: "a") { id } }')).toBe('{ login(username: "a") { id } }');
    expect(safeQuery('{ a(secret:"x \\" y", n: 1) }')).toBe('{ a(secret:"", n: 1) }');
    expect(safeQuery('{ a(token : -1.5e3, sessionId: 42) }')).toBe(
      '{ a(token : "", sessionId: "") }',
    );
    expect(safeQuery('{ a(input: {password: """p\nq""", name: "n"}) }')).toBe(
      '{ a(input: {password: "", name: "n"}) }',
    );
    expect(safeQuery('query($pw: String) { a(password: $pw, auth: BASIC) }')).toBe(
      'query($pw: String) { a(password: $pw, auth: BASIC) }',
    );
    expect(safeQuery('{ a(note: "password: \\"x\\"") }')).toBe('{ a(note: "password: \\"x\\"") }');
  });

  it('drops the userinfo from a kept URL, the host and the rest kept (D1711)', () => {
    expect(safeUrl('https://u:pass@host/x?api_key=1')).toBe('https://host/x?api_key=');
    expect(safeUrl('https://u@host:8443/x')).toBe('https://host:8443/x');
    expect(safeUrl('HTTP://u:p@ss@host?q=1#f')).toBe('HTTP://host?q=1#f');
    expect(safeUrl('//u:pass@host/x')).toBe('//host/x');
    expect(safeUrl('wss://:tok@host')).toBe('wss://host');
    expect(safeUrl('https://host/x?to=a@b.test')).toBe('https://host/x?to=a@b.test');
    expect(safeUrl('https://host/u@x')).toBe('https://host/u@x');
    expect(safeUrl('${var.baseUrl}/x@y')).toBe('${var.baseUrl}/x@y');
  });

  it('drops a credential query value from a URL, however the name is written', () => {
    expect(safeUrl('https://a.test/x')).toBe('https://a.test/x');
    expect(safeUrl('https://a.test/x?')).toBe('https://a.test/x?');
    expect(safeUrl('/x?API_KEY=1&q=a%20b&flag')).toBe('/x?API_KEY=&q=a%20b&flag');
    expect(safeUrl('/x?api%5Fkey=1&Password=p')).toBe('/x?api%5Fkey=&Password=');
    expect(safeUrl('/x?client_secret=s#frag?token=t')).toBe('/x?client_secret=#frag?token=');
    expect(safeUrl('/cb#access_token=a1&state=s')).toBe('/cb#access_token=&state=s');
    expect(safeUrl('/x?next=/a?key=k&b=1')).toBe('/x?next=/a?key=&b=1');
    expect(safeUrl('/x?%E0%A4%A=1&token=t')).toBe('/x?%E0%A4%A=1&token=');
    expect(safeUrl('/x?a+token=1')).toBe('/x?a+token=');
  });

  it('reads a credential query value slipped in by hand as empty', () => {
    const storage = memory();
    const store = new TabStore(storage, 'w');
    const tab = { kind: 'scratch', url: '/me?token=t1', query: [{ name: 'key', value: 'k1' }] };
    storage.data.set(store.key, JSON.stringify({ tabs: [tab] }));
    const read = store.read()?.tabs[0];
    expect(read?.kind === 'scratch' && [read.url, read.query[0]?.value]).toEqual([
      '/me?token=',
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

  it('keeps a JSON body and GraphQL variables without a credential field’s value (D1756)', () => {
    const storage = memory();
    const store = new TabStore(storage, 'w');
    const scratch = kept.tabs[1];
    if (scratch?.kind !== 'scratch') throw new Error('a scratch tab');
    const body = '{"username":"a","password":"P@ss"}';
    const gqlVariables = '{"input":{"user":"a","apiKey":"k-9","items":[{"refresh_token":"r-1"}]}}';
    store.write({ active: 0, tabs: [{ ...scratch, bodyMode: 'json', body, gqlVariables }] });
    const raw = storage.data.get('vc.client.tabs:w') ?? '';
    for (const value of ['P@ss', 'k-9', 'r-1']) expect(raw).not.toContain(value);
    const back = store.read()?.tabs[0];
    expect(back?.kind === 'scratch' && JSON.parse(back.body)).toEqual({
      username: 'a',
      password: '',
    });
    expect(back?.kind === 'scratch' && JSON.parse(back.gqlVariables)).toEqual({
      input: { user: 'a', apiKey: '', items: [{ refresh_token: '' }] },
    });
  });

  it('keeps a body with nothing to empty as typed, and empties a form-like pair', () => {
    expect(safeBody('{ "q": "shoes" }')).toBe('{ "q": "shoes" }');
    expect(safeBody('[1, {"secret": 2}]')).toBe('[\n  1,\n  {\n    "secret": ""\n  }\n]');
    expect(safeBody('user=ada&password=P%40ss&x=1')).toBe('user=ada&password=&x=1');
    expect(safeBody('user=ada\napi%5Fkey=k-1')).toBe('user=ada\napi%5Fkey=');
    expect(safeBody('plain text, no pairs')).toBe('plain text, no pairs');
    expect(safeBody('')).toBe('');
    expect(safeBody('"just a string"')).toBe('"just a string"');
  });

  it('keys the Scratch Pad and each project apart', () => {
    expect(workspaceOf({ scratchpad: true, name: 'Scratch Pad' })).toBe('scratchpad');
    const shop = workspaceOf({ scratchpad: false, name: 'shop' });
    expect(shop).toMatch(/^project-[0-9a-f]+$/);
    expect(workspaceOf({ scratchpad: false, name: 'shop' })).toBe(shop);
    expect(workspaceOf({ scratchpad: false, name: 'pay' })).not.toBe(shop);
  });
});
