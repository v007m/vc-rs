import { render, screen, waitFor, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { beforeAll, describe, expect, it } from 'vitest';
import { RunSession } from '#lib/run/session.svelte.ts';
import { fakeEngine } from '#lib/testing/engine.ts';
import { stubResizeObserver } from '#lib/testing/layout.ts';
import type { InitChoices, OnboardingPort } from '#lib/onboarding/port.ts';
import SlotHost from '#lib/testing/SlotHost.svelte';
import { Toasts } from '#lib/ui/toasts.svelte.ts';
import ClientScreen from './ClientScreen.svelte';
import { ClientLayout } from './layout.svelte.ts';
import type { CallInput, ClientPort, HarInput, SaveCallInput } from './port.ts';
import { noSeams } from './seams.ts';
import { ClientSession } from './session.svelte.ts';
import { TabStore } from './tabs.ts';

const body = { id: 'u_1', email: 'grace@example.com' };
const changes = {
  files: [{ path: 'services/users/recorded.test.yaml', before: '', after: 'id: users.recorded\n' }],
  titles: ['Add users.recorded#replaysSession', 'read 3 entries · filtered 1 static → 2 requests'],
};

/**
 * A folder with a config, or none (D760): `init` writes one once its preview's digest is given,
 * and the project then reads back as set up unless `reads` is false.
 */
function projectOf(configured: boolean, reads = true) {
  const inits: { choices: InitChoices; digest?: string | undefined }[] = [];
  const project = { configured: configured as boolean | undefined, load: () => Promise.resolve() };
  const files = [{ path: 'vibranium.config.yaml', before: '', after: 'syntaxVersion: 2\n' }];
  const setup: OnboardingPort = {
    init: (choices, digest) => {
      inits.push({ choices, digest });
      if (digest && reads) project.configured = true;
      return Promise.resolve({ available: true, value: { files, digest: 'dg', root: '/w/shop' } });
    },
    demo: () => Promise.reject(new Error('unused')),
  };
  return { project, setup, inits, toasts: new Toasts(() => 0) };
}

function setup(configured = true, reads = true) {
  const sent = {
    calls: [] as CallInput[],
    saves: [] as SaveCallInput[],
    imports: [] as HarInput[],
    collections: [] as string[],
  };
  const runs: string[][] = [];
  const port: ClientPort = {
    apis: () =>
      Promise.resolve([
        { id: 'users#listUsers', name: 'List users', path: 'u.api.yaml', vars: [] },
        { id: 'users#createUser', name: 'Create a user', path: 'u.api.yaml', vars: ['email'] },
      ]),
    flows: () =>
      Promise.resolve([{ id: 'users.recorded#replaysSession', name: 'Replays', steps: 2 }]),
    call: (input) => {
      sent.calls.push(input);
      const responseJson = JSON.stringify({ status: 201, headers: { 'x-id': 'u_1' }, body });
      return Promise.resolve({
        exit: 0,
        text: '201 Created · 9 ms · api expect passed',
        notices: [],
        responseJson,
        exchange: {
          method: 'POST',
          url: 'http://localhost:7421/users',
          status: 201,
          ms: 9,
          timing: { dnsMs: 1, connectMs: 2, firstByteMs: 5, downloadMs: 1, totalMs: 9 },
          requestHeaders: [],
          responseHeaders: [['x-id', 'u_1']],
          truncated: false,
        },
        checks: [
          {
            label: 'status',
            passed: true,
            expected: '201',
            actual: '201',
            location: 'services/users/users.api.yaml:20',
          },
        ],
        saved: [{ name: 'userId', from: '${response.body.id}', value: '"u_1"' }],
      });
    },
    readDefinition: (id) =>
      Promise.resolve({
        path: 'u.api.yaml',
        pointer: '/apis/0',
        digest: 'd1',
        node: { id: id.split('#')[1], method: 'POST', path: '/users' },
      }),
    explainApi: () => Promise.resolve({ vars: [], headers: [], curl: '', notices: [] }),
    editFile: () => Promise.reject(new Error('unused')),
    saveCallAsTest: (input) => {
      sent.saves.push(input);
      return Promise.resolve({
        id: input.testId,
        path: 'u.test.yaml',
        titles: [`Add ${input.testId}`],
      });
    },
    importHar: (input) => {
      sent.imports.push(input);
      return Promise.resolve(changes);
    },
    createCollection: (id) => {
      sent.collections.push(id);
      return Promise.resolve(`services/${id}/${id}.api.yaml`);
    },
  };
  const engine = fakeEngine({
    // eslint-disable-next-line require-yield -- the run ends without events
    async *run(request) {
      runs.push(request.selection?.ids ?? []);
    },
  });
  const client = new ClientSession(port);
  const session = new RunSession(engine);
  return {
    client,
    port,
    session,
    sent,
    runs,
    user: userEvent.setup(),
    ...projectOf(configured, reads),
  };
}

function show(s: ReturnType<typeof setup>, importing?: string, tabs?: TabStore): void {
  const layout = new ClientLayout(undefined);
  const { client, port, project, setup: onboarding, toasts } = s;
  const args = {
    client,
    port,
    layout,
    history: noSeams,
    project,
    setup: onboarding,
    toasts,
    importing,
    tabs,
  };
  render(SlotHost<typeof args>, { screen: ClientScreen, args });
}

async function rendered(configured = true, reads = true) {
  const s = setup(configured, reads);
  await s.client.load();
  show(s);
  return s;
}

/** What the screen's live status lines say. */
function said(): string[] {
  return screen.getAllByRole('status').map((line) => line.textContent ?? '');
}

beforeAll(stubResizeObserver);

describe('ClientScreen', () => {
  it('calls an api with a var and shows the status, body and headers', async () => {
    const { user, sent } = await rendered();
    await user.click(screen.getByRole('treeitem', { name: 'Create a user' }));
    await user.click(screen.getByRole('tab', { name: /^Vars/ }));
    await user.type(screen.getByRole('textbox', { name: 'email' }), 'grace@example.com');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(sent.calls).toEqual([
      { api: 'users#createUser', vars: ['email=grace@example.com'], keep: false },
    ]);
    const response = screen.getByRole('region', { name: 'Response' });
    expect(within(response).getByText('Created · 9 ms')).toBeTruthy();
    expect(within(response).getByText('checks pass')).toBeTruthy();
    expect(within(response).queryByText(/api expect/)).toBeNull();
    expect(within(response).getByText(/"u_1"/)).toBeTruthy();
    await user.click(within(response).getByRole('tab', { name: /^Headers/ }));
    expect(within(response).getByText('x-id')).toBeTruthy();
  });

  it('says there is no cookie jar and copies the body from ⋯ (D1718)', async () => {
    const { user, toasts } = await rendered();
    await user.click(screen.getByRole('treeitem', { name: 'Create a user' }));
    const response = screen.getByRole('region', { name: 'Response' });
    expect(within(response).getByText('Send the request to see the response')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await user.click(within(response).getByRole('tab', { name: 'Cookies' }));
    expect(within(response).getByText('The response set no cookies.')).toBeTruthy();
    expect(within(response).getByText(/keeps no cookie jar/)).toBeTruthy();
    await user.click(within(response).getByRole('button', { name: 'More response actions' }));
    await user.click(screen.getByRole('menuitem', { name: 'Copy body' }));
    expect(await navigator.clipboard.readText()).toContain('"u_1"');
    expect(toasts.list.at(-1)?.text).toBe('Copied the response body.');
  });

  it('shows the timing waterfall, the checks that ran and the values saved', async () => {
    const { user } = await rendered();
    await user.click(screen.getByRole('treeitem', { name: 'Create a user' }));
    await user.click(screen.getByRole('button', { name: 'Send' }));
    const response = screen.getByRole('region', { name: 'Response' });
    await user.click(within(response).getByRole('tab', { name: 'Timeline' }));
    const waterfall = within(response).getByRole('table', { name: 'Timing waterfall' });
    const phases = within(waterfall)
      .getAllByRole('rowheader')
      .map((th) => th.textContent);
    expect(phases).toEqual(['dns', 'connect', 'firstByte', 'download', 'total']);
    await user.click(within(response).getByRole('tab', { name: /^Checks/ }));
    const checks = within(response).getByRole('list', { name: 'Checks' });
    expect(checks.textContent?.replace(/\s+/g, ' ')).toContain('status held');
    const saved = within(response).getByRole('table', { name: 'Saved values' });
    expect(within(saved).getByRole('rowheader', { name: 'userId' })).toBeTruthy();
    expect(saved.textContent).toContain('${response.body.id}');
  });

  it('saves the call as a test expecting a chosen body field', async () => {
    const { user, sent } = await rendered();
    await user.click(screen.getByRole('treeitem', { name: 'List users' }));
    await user.keyboard('{Control>}{Enter}{/Control}');
    await user.click(screen.getByRole('button', { name: 'More save options' }));
    await user.click(screen.getByRole('menuitem', { name: /Save as test/ }));
    const dialog = screen.getByRole('dialog', { name: 'Save as test' });
    await user.type(
      within(dialog).getByRole('textbox', { name: 'Test ID' }),
      'users.crud#listsOne',
    );
    await user.click(within(dialog).getByRole('checkbox', { name: 'body.email' }));
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    expect(sent.saves[0]).toMatchObject({ testId: 'users.crud#listsOne', fields: ['body.email'] });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(said()).toContain('Add users.crud#listsOne');
  });

  it('makes a new collection from the ⊕ menu and reads the apis again', async () => {
    const { user, sent, toasts } = await rendered();
    await user.click(screen.getByRole('button', { name: 'New request, collection or import' }));
    await user.click(screen.getByRole('menuitem', { name: 'New collection…' }));
    const dialog = screen.getByRole('dialog', { name: 'New collection' });
    const name = within(dialog).getByRole('textbox', { name: 'Name' });
    await user.type(name, 'Git Hub');
    expect(within(dialog).getByText(/Use lower-case letters/)).toBeTruthy();
    await user.clear(name);
    await user.type(name, 'github{Enter}');
    expect(sent.collections).toEqual(['github']);
    expect(toasts.list.at(-1)?.text).toBe('Made services/github/github.api.yaml');
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('copies a Scratch Pad collection in when the page arrives to import it (D1690)', async () => {
    const s = setup();
    await s.client.load();
    show(s, 'github');
    const dialog = await screen.findByRole('dialog', { name: 'Import from the Scratch Pad' });
    expect(dialog.textContent).toContain('github');
    await s.user.click(within(dialog).getByRole('button', { name: 'Preview' }));
    await s.user.click(within(dialog).getByRole('button', { name: 'Write files' }));
    expect(s.sent.imports.map((i) => [i.kind, i.source, i.write])).toEqual([
      ['vibranium', 'scratchpad:github', false],
      ['vibranium', 'scratchpad:github', true],
    ]);
  });

  it('copies only the request Save to project was picked on (D1690)', async () => {
    const s = setup();
    await s.client.load();
    show(s, 'github#listRepos');
    const dialog = await screen.findByRole('dialog', { name: 'Import from the Scratch Pad' });
    expect(dialog.textContent).toContain('github#listRepos');
    await s.user.click(within(dialog).getByRole('button', { name: 'Preview' }));
    expect(s.sent.imports.map((i) => [i.source, i.only])).toEqual([
      ['scratchpad:github', ['github#listRepos']],
    ]);
  });

  it('previews a HAR import, shows a file diff and writes it', async () => {
    const { user, sent } = await rendered();
    await user.click(screen.getByRole('button', { name: 'New request, collection or import' }));
    await user.click(screen.getByRole('menuitem', { name: /Import HAR/ }));
    const dialog = screen.getByRole('dialog', { name: 'Import a HAR file' });
    await user.upload(within(dialog).getByLabelText('HAR file'), new File(['{}'], 's.har'));
    await user.type(
      within(dialog).getByRole('textbox', { name: 'Flow test' }),
      'users.recorded#replaysSession',
    );
    await user.click(within(dialog).getByRole('button', { name: 'Preview' }));
    const file = within(within(dialog).getByRole('list', { name: 'Changes' })).getByRole('button');
    await user.click(file);
    expect(
      within(dialog).getByRole('region', { name: /recorded\.test\.yaml/ }).textContent,
    ).toContain('Added: id: users.recorded');
    expect(within(dialog).getByText(/filtered 1 static/)).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Write files' }));
    expect(sent.imports.map((i) => i.write)).toEqual([false, true]);
    expect(said().join(' ')).toContain('Add users.recorded#replaysSession');
  });

  it('sets up a project from a scratch request, then saves it as an api (D760)', async () => {
    const { user, sent, inits } = await rendered(false);
    await user.click(
      within(screen.getByRole('navigation', { name: 'Open requests' })).getByRole('button', {
        name: 'New request',
      }),
    );
    await user.type(screen.getByRole('textbox', { name: 'URL' }), 'https://api.shop.io/orders');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    const setup = screen.getByRole('dialog', { name: 'Set up a project to save' });
    expect(
      within(setup).getByRole<HTMLInputElement>('textbox', { name: 'First service' }).value,
    ).toBe('shop');
    await user.click(within(setup).getByRole('button', { name: 'Preview' }));
    await user.click(within(setup).getByRole('button', { name: 'Write files' }));
    expect(inits.map((i) => [i.choices.baseUrl, i.choices.sample, i.digest])).toEqual([
      ['https://api.shop.io', false, undefined],
      ['https://api.shop.io', false, 'dg'],
    ]);
    const save = await screen.findByRole('dialog', { name: 'Save as api' });
    expect(within(save).queryByLabelText('HAR file')).toBeNull();
    await user.click(within(save).getByRole('button', { name: 'Preview' }));
    await user.click(within(save).getByRole('button', { name: 'Write files' }));
    const recording = JSON.parse(sent.imports[0]?.source ?? '{}');
    expect(recording.log.entries[0].request.url).toBe('https://api.shop.io/orders');
    expect(sent.imports.map((i) => i.write)).toEqual([false, true]);
    expect(sent.imports.map((i) => i.hosts)).toEqual([['api.shop.io'], ['api.shop.io']]);
  });

  it('says so, and does not ask again, when the new project does not read back', async () => {
    const { user, toasts } = await rendered(false, false);
    await user.click(
      within(screen.getByRole('navigation', { name: 'Open requests' })).getByRole('button', {
        name: 'New request',
      }),
    );
    await user.type(screen.getByRole('textbox', { name: 'URL' }), 'https://api.shop.io/orders');
    await user.keyboard('{Control>}s{/Control}');
    const setup = screen.getByRole('dialog', { name: 'Set up a project to save' });
    await user.click(within(setup).getByRole('button', { name: 'Preview' }));
    await user.click(within(setup).getByRole('button', { name: 'Write files' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(toasts.list.map((t) => t.text)).toContain(
      'The project was set up but could not be read yet. Try again.',
    );
  });

  it('saves straight away once the folder has a config', async () => {
    const { user, inits } = await rendered();
    await user.click(
      within(screen.getByRole('navigation', { name: 'Open requests' })).getByRole('button', {
        name: 'New request',
      }),
    );
    await user.click(screen.getByRole('button', { name: 'More save options' }));
    const item = screen.getByRole('menuitem', { name: /Save as…/ });
    expect(
      item.getAttribute('aria-disabled') ?? (item as HTMLButtonElement).disabled.toString(),
    ).toMatch(/true/);
    await user.keyboard('{Escape}');
    await user.type(screen.getByRole('textbox', { name: 'URL' }), 'http://localhost:7421/users');
    await user.click(screen.getByRole('button', { name: 'More save options' }));
    await user.click(screen.getByRole('menuitem', { name: /Save as…/ }));
    expect(screen.getByRole('dialog', { name: 'Save as api' })).toBeTruthy();
    expect(inits).toEqual([]);
  });

  it('keeps the stored tabs as they are while the apis fail to load (D1691)', async () => {
    const s = setup();
    let fail = true;
    const apis = s.port.apis;
    const client = new ClientSession({
      ...s.port,
      apis: () => (fail ? Promise.reject(new Error('engine down')) : apis()),
    });
    const data = new Map<string, string>();
    const storage = {
      getItem: (key: string) => data.get(key) ?? null,
      setItem: data.set.bind(data),
    };
    const raw = JSON.stringify({ tabs: [{ kind: 'api', api: 'users#listUsers' }], active: 0 });
    data.set('vc.client.tabs:w', raw);
    await client.load();
    show({ ...s, client }, undefined, new TabStore(storage, 'w'));
    await Promise.resolve();
    expect([client.tabs.length, data.get('vc.client.tabs:w')]).toEqual([0, raw]);
    fail = false;
    await client.load();
    await waitFor(() => expect(client.tabs.map((tab) => tab.title)).toEqual(['List users']));
    expect(data.get('vc.client.tabs:w')).toBe(raw);
  });

  it('asks for the project setup before a HAR import in a folder without one', async () => {
    const { user } = await rendered(false);
    await user.click(screen.getByRole('button', { name: 'New request, collection or import' }));
    await user.click(screen.getByRole('menuitem', { name: /Import HAR/ }));
    const setup = screen.getByRole('dialog', { name: 'Set up a project to save' });
    expect(
      within(setup).getByRole<HTMLInputElement>('checkbox', { name: 'Add a sample test' }).checked,
    ).toBe(false);
  });
});
