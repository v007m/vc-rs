import { Code, ConnectError } from '@connectrpc/connect';
import { render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { beforeAll, describe, expect, it } from 'vitest';
import { stubResizeObserver } from '#lib/testing/layout.ts';
import { MASKED } from '#lib/settings/port.ts';
import RequestHost from '#lib/testing/RequestHost.svelte';
import { Toasts } from '#lib/ui/toasts.svelte.ts';
import type { ApiDraft, CallInput, ClientPort, ExplainedApi, WrittenDefinition } from './port.ts';
import { ClientSession } from './session.svelte.ts';

const WRITTEN: WrittenDefinition = {
  path: 'services/users/users.api.yaml',
  pointer: '/apis/1',
  digest: 'd1',
  node: {
    id: 'createUser',
    method: 'POST',
    path: '/users',
    headers: { 'X-Key': MASKED },
    body: { email: '${var.email}' },
    expect: { status: 201 },
  },
};

const EXPLAINED: ExplainedApi = {
  vars: [{ key: 'vars.email', layers: [{ value: 'a@example.com', source: 'profile dev' }] }],
  headers: [{ name: 'X-Trace', value: 't1', from: 'config headers' }],
  curl: '',
  notices: [],
};

function setup(overrides: Partial<ClientPort> = {}) {
  const sent = { calls: [] as CallInput[], edits: [] as { draft: ApiDraft; write: boolean }[] };
  const port: ClientPort = {
    apis: () =>
      Promise.resolve([
        { id: 'users#createUser', name: 'Create a user', path: WRITTEN.path, vars: ['email'] },
      ]),
    flows: () => Promise.resolve([]),
    call: (input) => {
      sent.calls.push(input);
      return Promise.resolve({ exit: 0, text: '201', notices: [], checks: [], saved: [] });
    },
    readDefinition: () => Promise.resolve(WRITTEN),
    explainApi: () => Promise.resolve(EXPLAINED),
    editFile: (draft, write) => {
      sent.edits.push({ draft, write });
      const diff = '-  method: POST\n+  method: PUT\n';
      return Promise.resolve({ diff, digest: 'd2', written: write, problems: 0 });
    },
    saveCallAsTest: () => Promise.reject(new Error('unused')),
    importHar: () => Promise.reject(new Error('unused')),
    createCollection: (id) => Promise.resolve(`services/${id}/${id}.api.yaml`),
    ...overrides,
  };
  return { port, sent, user: userEvent.setup() };
}

async function rendered(overrides: Partial<ClientPort> = {}) {
  const s = setup(overrides);
  const client = new ClientSession(s.port);
  await client.load();
  await client.open('users#createUser');
  const toasts = new Toasts(() => 0);
  render(RequestHost, { client, port: s.port, toasts });
  return { ...s, client, toasts };
}

/** What the screen's live status line says. */
function said(): string[] {
  return screen.getAllByRole('status').map((line) => line.textContent ?? '');
}

/** Picks `name` from the Save button's menu. */
async function saveMenu(user: ReturnType<typeof userEvent.setup>, name: RegExp): Promise<void> {
  await user.click(screen.getByRole('button', { name: 'More save options' }));
  await user.click(screen.getByRole('menuitem', { name }));
}

/** Opens one of the request card's tabs, whose name may carry a count. */
async function part(user: ReturnType<typeof userEvent.setup>, name: string): Promise<void> {
  await user.click(screen.getByRole('tab', { name: new RegExp(`^${name}`) }));
}

/** Opens the code panel on its cURL. */
async function showCode(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(screen.getByRole('button', { name: 'Code: cURL, vc call, YAML' }));
  return screen.getByRole('complementary', { name: 'Code' });
}

beforeAll(stubResizeObserver);

describe('RequestPanel', () => {
  it('sends the api as edited, with a masked header read-only', async () => {
    const { user, sent } = await rendered();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Method or type' }), 'PUT');
    await user.clear(screen.getByRole('textbox', { name: 'Path' }));
    await user.type(screen.getByRole('textbox', { name: 'Path' }), '/people');
    await part(user, 'Headers');
    expect(screen.getByRole('textbox', { name: 'Header name' }).hasAttribute('readonly')).toBe(
      true,
    );
    expect(screen.queryByRole('textbox', { name: 'X-Key value' })).toBeNull();
    const inherited = screen.getByRole('table', { name: 'Inherited headers' });
    expect(within(inherited).getByRole('rowheader', { name: 'X-Trace' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(sent.calls[0]?.draft).toEqual({
      path: WRITTEN.path,
      digest: 'd1',
      edits: [
        { pointer: '/apis/1/method', op: 'set', value: 'PUT' },
        { pointer: '/apis/1/path', op: 'set', value: '/people' },
      ],
    });
  });

  it('says a masked header keeps its name, and sends it unchanged', async () => {
    const { client, user, sent } = await rendered();
    const row = client.request?.form.headers[0];
    if (!row) throw new Error('no header row');
    row.name = 'X-Api-Key';
    const notices = await screen.findByRole('list', { name: 'Not saved' });
    expect(within(notices).getByRole('listitem').textContent).toBe(
      'Header X-Api-Key holds a secret, so it is not saved under a new name; rename it in the api file.',
    );
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(sent.calls[0]?.draft).toBeUndefined();
  });

  it('will not send or save a JSON body that does not parse', async () => {
    const { user, sent, toasts } = await rendered();
    await part(user, 'Body');
    const body = screen.getByRole('textbox', { name: 'JSON body' });
    await user.type(body, '{{');
    expect(screen.getByText('The body is not JSON. Fix it, or send it as text.')).toBeTruthy();
    expect(body.getAttribute('aria-invalid')).toBe('true');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(sent.calls).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(sent.edits).toEqual([]);
    expect(toasts.list.at(-1)?.text).toBe('The body is not JSON. Fix it, or send it as text.');
  });

  it('sets the api’s own auth from the Auth tab, as an edit to save (D1698)', async () => {
    const { user, client } = await rendered();
    await part(user, 'Auth');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Auth' }), 'none');
    expect(client.request?.edits).toEqual([{ pointer: '/apis/1/auth', op: 'set', value: 'none' }]);
    expect(screen.getByText('No auth is sent with this request.')).toBeTruthy();
  });

  it('adds a check for this request alone and lists the api’s own', async () => {
    const { user, sent } = await rendered();
    await part(user, 'Checks');
    expect(screen.getByRole('list', { name: 'Api checks' }).textContent).toContain('status: 201');
    await user.type(screen.getByRole('textbox', { name: 'Expected value' }), 'ok');
    await user.click(screen.getByRole('button', { name: 'Add check' }));
    expect(screen.getByText(/A status is a code such as 201/)).toBeTruthy();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Check' }), 'timing');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Matcher' }), 'lt');
    await user.clear(screen.getByRole('textbox', { name: 'Expected value' }));
    await user.type(screen.getByRole('textbox', { name: 'Expected value' }), '500ms');
    await user.click(screen.getByRole('button', { name: 'Add check' }));
    const added = screen.getByRole('list', { name: 'Added checks' });
    expect(added.textContent).toContain('timing total lt 500ms');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(sent.calls[0]?.draft?.edits).toEqual([
      { pointer: '/apis/1/expect/timing/total', op: 'set', value: { $lt: '500ms' } },
    ]);
  });

  it('reviews the edits as a diff, then saves them', async () => {
    const { user, sent } = await rendered();
    await user.click(screen.getByRole('button', { name: 'More save options' }));
    const review = screen.getByRole('menuitem', { name: /Review changes/ });
    expect(review.getAttribute('aria-disabled') ?? String(review.hasAttribute('disabled'))).toBe(
      'true',
    );
    await user.keyboard('{Escape}');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Method or type' }), 'PUT');
    await saveMenu(user, /Review changes/);
    const dialog = screen.getByRole('dialog', { name: 'Save changes to users#createUser' });
    const diff = await within(dialog).findByLabelText(`Changes to ${WRITTEN.path}`);
    expect(diff.textContent).toContain('+  method: PUT');
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    expect(sent.edits.map((e) => e.write)).toEqual([false, true]);
    expect(sent.edits[1]?.draft.edits).toEqual([
      { pointer: '/apis/1/method', op: 'set', value: 'PUT' },
    ]);
    expect(said()).toContain('Saved users#createUser.');
  });

  it('writes the edits at once on ⌘S and says where (D1697)', async () => {
    const { user, sent, toasts } = await rendered();
    await user.keyboard('{Control>}s{/Control}');
    expect(toasts.list.map((t) => t.text)).toEqual(['Nothing to save: this request has no edits.']);
    await user.selectOptions(screen.getByRole('combobox', { name: 'Method or type' }), 'PUT');
    expect(screen.getByRole('img', { name: 'unsaved changes' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(sent.edits.map((e) => e.write)).toEqual([true]);
    expect(toasts.list.at(-1)?.text).toBe(`Saved to ${WRITTEN.path}`);
  });

  it('says the file changed on disk when a save races it, and reloads', async () => {
    let reads = 0;
    const { user } = await rendered({
      readDefinition: () => Promise.resolve({ ...WRITTEN, digest: `d${++reads}` }),
      editFile: (_draft, write) =>
        write
          ? Promise.reject(new ConnectError('changed', Code.Aborted))
          : Promise.resolve({ diff: '+x', digest: 'd2', written: false, problems: 0 }),
    });
    await user.selectOptions(screen.getByRole('combobox', { name: 'Method or type' }), 'PUT');
    await saveMenu(user, /Review changes/);
    const dialog = screen.getByRole('dialog');
    await within(dialog).findByLabelText(`Changes to ${WRITTEN.path}`);
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    const banner = within(dialog).getByRole('alert');
    expect(banner.textContent).toContain('changed on disk since you opened it');
    await user.click(within(banner).getByRole('button', { name: 'Reload from disk' }));
    expect(reads).toBe(2);
    expect(within(dialog).queryByRole('alert')).toBeNull();
  });

  it('shows the vars the project sets and the curl of the request as it would be sent now', async () => {
    const explained: { vars: readonly string[]; draft?: ApiDraft }[] = [];
    const { user } = await rendered({
      explainApi: (_api, vars, draft) => {
        explained.push({ vars, draft });
        return Promise.resolve({ ...EXPLAINED, curl: "curl -X PUT 'http://x/users'" });
      },
    });
    await user.selectOptions(screen.getByRole('combobox', { name: 'Method or type' }), 'PUT');
    await part(user, 'Vars');
    const layers = screen.getByRole('table', { name: 'Vars from the project' });
    expect(layers.textContent).toContain('profile dev');
    const panel = await showCode(user);
    expect((await within(panel).findByLabelText('Code text')).textContent).toContain('curl -X PUT');
    await user.click(within(panel).getByRole('button', { name: 'vc call' }));
    expect((await within(panel).findByLabelText('Code text')).textContent).toBe(
      'vc call users#createUser',
    );
    await user.click(within(panel).getByRole('button', { name: 'YAML' }));
    const yaml = await within(panel).findByLabelText('Code text');
    expect(yaml.textContent).toContain('method: POST');
    expect(within(panel).getByText(/Your unsaved edits are not in it/)).toBeTruthy();
    const last = explained.at(-1);
    expect(last?.draft?.edits).toEqual([{ pointer: '/apis/1/method', op: 'set', value: 'PUT' }]);
    expect(last?.draft?.digest).toBe('d1');
  });

  it('keeps the curl dialog shut and names the change when the file moved on', async () => {
    let opens = 0;
    const { user, client } = await rendered({
      explainApi: () =>
        ++opens === 1
          ? Promise.resolve({ ...EXPLAINED, curl: 'curl -X POST' })
          : Promise.reject(new ConnectError('changed', Code.Aborted)),
    });
    const panel = await showCode(user);
    expect(await within(panel).findByText('changed')).toBeTruthy();
    expect(within(panel).queryByLabelText('Code text')).toBeNull();
    expect(client.error).toContain('changed');
    expect(client.request?.state).toBe('conflict');
  });
});
