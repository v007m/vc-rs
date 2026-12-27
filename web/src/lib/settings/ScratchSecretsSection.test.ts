import { render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { ScratchSecrets, type ScratchSecretsPort } from './scratchSecrets.svelte.ts';
import ScratchSecretsSection from './ScratchSecretsSection.svelte';

async function setup(lifetime = '') {
  let list = [
    { name: 'API_KEY', stored: true },
    { name: 'OLD', stored: false },
  ];
  const port: ScratchSecretsPort = {
    list: vi.fn(async () => ({ entries: list, lifetime })),
    set: vi.fn(async (name: string) => {
      if (!list.some((s) => s.name === name)) list = [...list, { name, stored: true }];
    }),
    remove: vi.fn(async (names: readonly string[] | 'all') => {
      const gone = names === 'all' ? list.map((s) => s.name) : [...names];
      list = list.filter((s) => !gone.includes(s.name));
      return { removed: gone, kept: [] };
    }),
  };
  const secrets = new ScratchSecrets(port);
  await secrets.load();
  const view = render(ScratchSecretsSection, { secrets });
  return { port, secrets, view, user: userEvent.setup() };
}

const section = () => screen.getByRole('region', { name: 'Scratch Pad secrets' });

describe('ScratchSecretsSection', () => {
  it('lists the names with stored or missing, and no value anywhere', async () => {
    const { view } = await setup();
    const rows = within(section()).getAllByRole('row').slice(1);
    expect(rows.map((r) => [...r.children].slice(0, 2).map((c) => c.textContent))).toEqual([
      ['API_KEY', 'stored'],
      ['OLD', 'missing'],
    ]);
    expect(view.container.querySelectorAll('input')).toHaveLength(0);
  });

  it('replaces a value through a password field, then forgets it', async () => {
    const { user, port, view } = await setup();
    await user.click(within(section()).getByRole('button', { name: 'Replace API_KEY' }));
    const dialog = screen.getByRole('dialog', { name: 'Replace API_KEY' });
    const field = within(dialog).getByLabelText('Value');
    expect(field.getAttribute('type')).toBe('password');
    await user.type(field, 'hunter2');
    await user.click(within(dialog).getByRole('button', { name: 'Store' }));
    expect(port.set).toHaveBeenCalledWith('API_KEY', 'hunter2');
    expect(screen.queryByRole('dialog', { name: 'Replace API_KEY' })).toBeNull();
    expect(within(section()).getByRole('status').textContent).toBe('Stored API_KEY.');
    expect(view.container.innerHTML).not.toContain('hunter2');
    expect(document.body.innerHTML).not.toContain('hunter2');
  });

  it('adds a new secret by name, refusing a bad name', async () => {
    const { user, port } = await setup();
    await user.click(within(section()).getByRole('button', { name: 'New secret…' }));
    const dialog = screen.getByRole('dialog', { name: 'New Scratch Pad secret' });
    await user.type(within(dialog).getByLabelText('Name'), '1bad');
    await user.type(within(dialog).getByLabelText('Value'), 'v');
    expect(within(dialog).getByRole('button', { name: 'Store' })).toHaveProperty('disabled', true);
    await user.clear(within(dialog).getByLabelText('Name'));
    await user.type(within(dialog).getByLabelText('Name'), 'NEW_TOKEN');
    await user.click(within(dialog).getByRole('button', { name: 'Store' }));
    expect(port.set).toHaveBeenCalledWith('NEW_TOKEN', 'v');
    expect(within(section()).getByText('NEW_TOKEN')).toBeTruthy();
  });

  it('deletes one, and removes all after asking', async () => {
    const { user, port } = await setup();
    await user.click(within(section()).getByRole('button', { name: 'Delete OLD' }));
    expect(port.remove).toHaveBeenCalledWith(['OLD']);
    expect(within(section()).getByRole('status').textContent).toBe('Deleted OLD.');
    await user.click(
      within(section()).getByRole('button', { name: 'Remove all Scratch Pad secrets…' }),
    );
    const dialog = screen.getByRole('dialog', { name: 'Remove all Scratch Pad secrets?' });
    await user.click(within(dialog).getByRole('button', { name: 'Remove all' }));
    expect(port.remove).toHaveBeenLastCalledWith('all');
    expect(within(section()).getByText('No Scratch Pad secrets yet.')).toBeTruthy();
  });

  it('says how long a value lasts only when the keychain forgets values on its own', async () => {
    const { view } = await setup(
      'on Linux the kernel keyring keeps a value for the login session only',
    );
    expect(within(section()).getByRole('note').textContent).toBe(
      'On Linux the kernel keyring keeps a value for the login session only.',
    );
    view.unmount();
    await setup();
    expect(within(section()).queryByRole('note')).toBeNull();
  });
});
