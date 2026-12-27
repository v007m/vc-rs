import { Code, ConnectError } from '@connectrpc/connect';
import { describe, expect, it } from 'vitest';
import type { ApiDraft, CallInput, ClientPort, SaveCallInput } from './port.ts';
import { noSeams } from './seams.ts';
import { ClientSession } from './session.svelte.ts';

const apis = [
  { id: 'users#listUsers', name: 'List users', path: 'services/users/users.api.yaml', vars: [] },
  {
    id: 'users#createUser',
    name: 'Create a user',
    path: 'services/users/users.api.yaml',
    vars: ['name', 'email'],
  },
];

const created = JSON.stringify({ status: 201, headers: {}, body: { id: 'u_1', tags: [] } });

const WRITTEN = {
  path: 'services/users/users.api.yaml',
  pointer: '/apis/1',
  digest: 'd1',
  node: { id: 'createUser', method: 'POST', path: '/users', expect: { status: 201 } },
};

function fakePort(overrides: Partial<ClientPort> = {}): ClientPort {
  return {
    apis: () => Promise.resolve(apis),
    flows: () => Promise.resolve([]),
    call: () =>
      Promise.resolve({
        exit: 0,
        text: '201 Created',
        notices: [],
        checks: [],
        saved: [],
        responseJson: created,
      }),
    saveCallAsTest: () => Promise.resolve({ id: '', path: '', titles: [] }),
    importHar: () => Promise.resolve({ files: [], titles: [] }),
    createCollection: (id) => Promise.resolve(`services/${id}/${id}.api.yaml`),
    readDefinition: () => Promise.resolve(WRITTEN),
    explainApi: () => Promise.resolve({ vars: [], headers: [], curl: '', notices: [] }),
    editFile: () => Promise.resolve({ diff: '', digest: 'd2', written: true, problems: 0 }),
    ...overrides,
  };
}

async function opened(port: ClientPort, id = 'users#createUser'): Promise<ClientSession> {
  const session = new ClientSession(port);
  await session.load();
  await session.open(id);
  return session;
}

describe('ClientSession', () => {
  it('opens an api with a row per declared var', async () => {
    const session = await opened(fakePort());
    expect(session.vars).toEqual([
      { name: 'name', value: '' },
      { name: 'email', value: '' },
    ]);
  });

  it('sends only the vars that have a value and reads the response', async () => {
    const sent: unknown[] = [];
    const session = await opened(
      fakePort({
        call: (input) => {
          sent.push(input);
          return Promise.resolve({
            exit: 0,
            text: '201',
            notices: [],
            checks: [],
            saved: [],
            responseJson: created,
          });
        },
      }),
    );
    session.vars[1] = { name: 'email', value: 'a@x' };
    session.addVar();
    session.vars[2] = { name: ' extra ', value: '1' };
    await session.send();
    expect(sent).toEqual([
      { api: 'users#createUser', vars: ['email=a@x', 'extra=1'], keep: false },
    ]);
    expect(session.result?.response?.status).toBe(201);
    expect(session.result?.fields).toEqual(['body.id']);
  });

  it('saves the last call with its response, and reports what was added', async () => {
    const saved: SaveCallInput[] = [];
    const session = await opened(
      fakePort({
        saveCallAsTest: (input) => {
          saved.push(input);
          return Promise.resolve({
            id: input.testId,
            path: 'c.test.yaml',
            titles: ['Add users.crud#createsOne'],
          });
        },
      }),
    );
    await session.send();
    expect(await session.saveAsTest('users.crud#createsOne', ['body.id'])).toBe(
      'Add users.crud#createsOne',
    );
    expect(saved[0]).toMatchObject({
      api: 'users#createUser',
      responseJson: created,
      fields: ['body.id'],
    });
  });

  it('shows the engine error and keeps the last result', async () => {
    const session = await opened(
      fakePort({ call: () => Promise.reject(new ConnectError('unknown api', Code.NotFound)) }),
    );
    await session.send();
    expect(session.error).toBe('unknown api');
    expect(session.result).toBeUndefined();
    expect(session.sending).toBe(false);
  });

  it('sends the request as edited, with the added checks, and saves only the edits', async () => {
    const sent: CallInput[] = [];
    const saves: [ApiDraft, boolean][] = [];
    const session = await opened(
      fakePort({
        call: (input) => {
          sent.push(input);
          return Promise.resolve({ exit: 0, text: '', notices: [], checks: [], saved: [] });
        },
        editFile: (draft, write) => {
          saves.push([draft, write]);
          return Promise.resolve({ diff: '+x', digest: 'd2', written: write, problems: 0 });
        },
      }),
    );
    const request = session.request;
    if (!request) throw new Error('open made no request');
    await session.send();
    expect(sent[0]?.draft).toBeUndefined();
    request.form.path = '/people';
    expect(request.addCheck({ kind: 'status', path: '', op: 'equals', value: '202' })).toBe(
      undefined,
    );
    await session.send();
    const path = { pointer: '/apis/1/path', op: 'set', value: '/people' };
    expect(sent[1]?.draft).toEqual({
      path: WRITTEN.path,
      digest: 'd1',
      edits: [
        path,
        { pointer: '/apis/1/expect/status', op: 'remove' },
        { pointer: '/apis/1/expect/status', op: 'set', value: 202 },
      ],
    });
    await request.review();
    expect(request.diff).toBe('+x');
    await request.save();
    expect(saves.map(([draft, write]) => [draft.edits, write])).toEqual([
      [[path], false],
      [[path], true],
    ]);
    expect(request.checks).toHaveLength(1);
  });

  it('marks the request stale when its file changed, and sends no body that is not JSON', async () => {
    let calls = 0;
    const session = await opened(
      fakePort({
        call: () => {
          calls += 1;
          return Promise.reject(new ConnectError('changed since it was opened', Code.Aborted));
        },
      }),
    );
    const request = session.request;
    if (!request) throw new Error('open made no request');
    request.form.path = '/people';
    await session.send();
    expect([request.state, calls]).toEqual(['conflict', 1]);
    request.form.bodyMode = 'json';
    request.form.body = '{';
    await session.send();
    expect(calls).toBe(1);
  });
});

describe('ClientSession tabs', () => {
  it('opens a tab per api, brings an open one back to the front, and closes to a neighbour', async () => {
    const session = await opened(fakePort(), 'users#listUsers');
    await session.open('users#createUser');
    await session.open('users#listUsers');
    expect(session.tabs.map((t) => t.title)).toEqual(['List users', 'Create a user']);
    expect(session.current?.id).toBe('users#listUsers');
    session.close(session.tabs[0]?.id ?? '');
    expect(session.current?.id).toBe('users#createUser');
    session.close(session.tabs[0]?.id ?? '');
    expect([session.tab, session.request, session.vars]).toEqual([undefined, undefined, []]);
  });

  it('keeps each tab its own vars and result', async () => {
    const session = await opened(fakePort());
    session.vars[0] = { name: 'name', value: 'Ada' };
    await session.send();
    const first = session.tab?.id ?? '';
    await session.open('users#listUsers');
    expect([session.vars, session.result]).toEqual([[], undefined]);
    session.activate(first);
    expect(session.vars[0]?.value).toBe('Ada');
    expect(session.result?.response?.status).toBe(201);
  });

  it('sends a scratch tab through the ad hoc seam and says when it is not available yet', async () => {
    const asked: unknown[] = [];
    const session = new ClientSession(fakePort(), {
      ...noSeams,
      callAdhoc: (request) => {
        asked.push(request);
        return Promise.resolve({ available: false, reason: 'Not available yet.' });
      },
    });
    const tab = session.scratch();
    await tab.send();
    expect(asked).toEqual([]);
    tab.method = 'POST';
    tab.url = ' https://api.example.com/users ';
    tab.addRow('headers');
    tab.headers[0] = { name: 'X-Trace', value: '1', on: true };
    tab.addRow('query');
    tab.addRow('query');
    tab.query[0] = { name: 'page', value: '2', on: true };
    tab.removeRow('query', 1);
    [tab.bodyMode, tab.body] = ['json', '{}'];
    await session.send();
    expect(asked).toEqual([
      {
        type: 'http',
        method: 'POST',
        url: 'https://api.example.com/users',
        headers: [
          ['X-Trace', '1'],
          ['content-type', 'application/json'],
        ],
        query: [['page', '2']],
        body: '{}',
        vars: [],
      },
    ]);
    expect([tab.unavailable, session.current, session.sending]).toEqual([
      'Not available yet.',
      undefined,
      false,
    ]);
  });

  it('keeps its tabs without credential header values and opens them again (D1691)', async () => {
    const session = await opened(fakePort(), 'users#listUsers');
    const scratch = session.scratch();
    scratch.url = 'https://api.test/me';
    scratch.headers = [
      { name: 'authorization', value: 'Bearer abc', on: true },
      { name: 'accept', value: 'text/plain', on: true },
    ];
    const kept = session.snapshot();
    expect(kept.active).toBe(1);
    expect(JSON.stringify(kept)).not.toContain('Bearer abc');
    const again = new ClientSession(fakePort());
    await again.load();
    await again.restore({ ...kept, tabs: [...kept.tabs, { kind: 'api', api: 'users#gone' }] });
    expect(again.tabs.map((tab) => tab.title)).toEqual(['List users', 'Untitled request']);
    expect(again.tab?.kind).toBe('scratch');
    const back = again.tab?.kind === 'scratch' ? again.tab : undefined;
    expect(back?.url).toBe('https://api.test/me');
    expect(back?.headers.map((row) => row.value)).toEqual(['', 'text/plain']);
  });

  it('keeps no credential query value, in a row or the URL (D1711)', async () => {
    const session = await opened(fakePort(), 'users#listUsers');
    const scratch = session.scratch();
    scratch.url = 'https://api.test/me?access_token=at-9f2c&page=2';
    scratch.query = [{ name: 'api_key', value: 'k-live-51Hx9', on: true }];
    const kept = session.snapshot();
    expect(JSON.stringify(kept)).not.toContain('at-9f2c');
    expect(JSON.stringify(kept)).not.toContain('k-live-51Hx9');
    const tab = kept.tabs[1];
    expect(tab?.kind === 'scratch' && [tab.url, tab.query]).toEqual([
      'https://api.test/me?access_token=&page=2',
      [{ name: 'api_key', value: '', on: true }],
    ]);
    session.close(scratch.id);
    await session.reopen();
    const back = session.tab?.kind === 'scratch' ? session.tab : undefined;
    expect([back?.url, back?.query[0]?.value]).toEqual([
      'https://api.test/me?access_token=at-9f2c&page=2',
      'k-live-51Hx9',
    ]);
  });

  it('is loaded only once the apis read, so kept tabs wait for them', async () => {
    let fail = true;
    const port = fakePort({
      apis: () => (fail ? Promise.reject(new Error('engine down')) : Promise.resolve(apis)),
    });
    const session = new ClientSession(port);
    await session.load();
    expect([session.loaded, session.error]).toEqual([false, 'engine down']);
    fail = false;
    await session.load();
    expect([session.loaded, session.error]).toEqual([true, undefined]);
  });

  it('opens kept tabs ahead of the ones opened while the apis could not load', async () => {
    const session = new ClientSession(fakePort());
    const meanwhile = session.scratch();
    await session.load();
    const kept = {
      active: 0,
      tabs: [
        { kind: 'api', api: 'users#listUsers' },
        { kind: 'api', api: 'users#gone' },
      ] as const,
    };
    await session.restore(kept);
    expect(session.tabs.map((tab) => tab.title)).toEqual(['List users', 'Untitled request']);
    expect(session.activeId).toBe(meanwhile.id);
    expect(session.snapshot().tabs[0]).toEqual({ kind: 'api', api: 'users#listUsers' });
  });

  it('opens closed tabs again, last first, a scratch tab with its values (D1701)', async () => {
    const session = await opened(fakePort(), 'users#listUsers');
    const scratch = session.scratch();
    scratch.url = 'https://api.test/me';
    scratch.headers = [{ name: 'authorization', value: 'Bearer abc', on: true }];
    session.close(scratch.id);
    session.close(session.tabs[0]?.id ?? '');
    expect([session.tabs.length, session.reopenable]).toEqual([0, true]);
    await session.reopen();
    expect(session.current?.id).toBe('users#listUsers');
    await session.reopen();
    const back = session.tab?.kind === 'scratch' ? session.tab : undefined;
    expect([back?.url, back?.headers[0]?.value]).toEqual(['https://api.test/me', 'Bearer abc']);
    expect(session.reopenable).toBe(false);
    await session.reopen();
    expect(session.tabs.length).toBe(2);
  });

  it('steps round the tabs both ways and picks one by place', async () => {
    const session = await opened(fakePort(), 'users#listUsers');
    session.scratch();
    session.scratch();
    const ids = session.tabs.map((t) => t.id);
    session.step(1);
    expect(session.activeId).toBe(ids[0]);
    session.step(-1);
    expect(session.activeId).toBe(ids[2]);
    session.pick(2);
    expect(session.activeId).toBe(ids[1]);
    session.pick(9);
    expect(session.activeId).toBe(ids[1]);
  });

  it('calls an api tab dirty while it has edits not yet written', async () => {
    const session = await opened(fakePort());
    const tab = session.call;
    expect(tab?.dirty).toBe(false);
    if (tab) tab.request.form.method = 'PUT';
    expect(tab?.dirty).toBe(true);
    expect(session.scratch().dirty).toBe(false);
  });
});
