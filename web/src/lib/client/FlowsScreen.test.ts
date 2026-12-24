import { render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import FlowsScreen from './FlowsScreen.svelte';
import type { ClientPort } from './port.ts';

const FLOW = 'users.recorded#replaysSession';

function setup() {
  const runs: string[][] = [];
  const port: Pick<ClientPort, 'apis' | 'flows' | 'readDefinition' | 'editFile'> = {
    apis: () =>
      Promise.resolve([
        { id: 'users#listUsers', name: 'List users', path: 'u.api.yaml', vars: [] },
        { id: 'users#createUser', name: 'Create a user', path: 'u.api.yaml', vars: ['email'] },
      ]),
    flows: () => Promise.resolve([{ id: FLOW, name: 'Replays', steps: 2 }]),
    readDefinition: () =>
      Promise.resolve({
        path: 'services/users/recorded.test.yaml',
        pointer: '/tests/0',
        digest: 'd1',
        node: { id: 'replaysSession', steps: [{ call: 'users#listUsers' }] },
      }),
    editFile: () => Promise.resolve({ diff: '', digest: 'd2', written: true, problems: 0 }),
  };
  const session = {
    running: false,
    start: (request: { selection?: { ids?: string[] } }) => {
      runs.push(request.selection?.ids ?? []);
      return Promise.resolve();
    },
  };
  return { port, session, runs, user: userEvent.setup() };
}

describe('FlowsScreen (Tests › Flows, D1693)', () => {
  it('lists the flow tests and runs one', async () => {
    const { port, session, runs, user } = setup();
    render(FlowsScreen, { port, session: session as never });
    const flows = screen.getByRole('list', { name: 'Flow tests' });
    await user.click(await within(flows).findByRole('button', { name: `Run ${FLOW}` }));
    expect(runs).toEqual([[FLOW]]);
  });

  it('opens the flow from ?flow=, edits it below the list, and runs it only as saved', async () => {
    const { port, session, user } = setup();
    render(FlowsScreen, { port, session: session as never, initial: FLOW });
    const api = await screen.findByRole('combobox', { name: 'Stage 1 api' });
    await user.selectOptions(api, 'users#createUser');
    const run = screen.getByRole('button', { name: `Run ${FLOW}` });
    expect(run).toHaveProperty('disabled', true);
    await user.click(screen.getByRole('button', { name: 'Discard' }));
    expect(run).toHaveProperty('disabled', false);
  });
});
