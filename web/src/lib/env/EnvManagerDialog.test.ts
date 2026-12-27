import { render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { PointerEdit } from '#lib/settings/configEdits.ts';
import { cellKey, gridOf } from './envGrid.ts';
import EnvManagerDialog from './EnvManagerDialog.svelte';
import { EnvManager, type EnvFilesPort } from './envManager.svelte.ts';

const grid = () =>
  gridOf(
    ['dev', 'prod'],
    [
      {
        key: 'vars.baseUrl',
        layers: [{ value: 'http://localhost', source: 'vibranium.config.yaml' }],
      },
      { key: 'vars.token', layers: [{ value: '••••', source: 'profile prod' }] },
    ],
  );

async function setup() {
  const save = vi.fn<EnvFilesPort['save']>(async () => ({
    diff: '',
    digest: 'd2',
    written: true,
    problems: 0,
  }));
  const manager = new EnvManager({ open: async () => ({ grid: grid(), digest: 'd1' }), save });
  await manager.open();
  const onsaved = vi.fn();
  render(EnvManagerDialog, { manager, onclose: vi.fn(), onsaved });
  const dialog = screen.getByRole('dialog', { name: 'Manage environments' });
  return { save, onsaved, dialog, user: userEvent.setup(), manager };
}

describe('EnvManagerDialog', () => {
  it('shows variables by environment, a secret locked and never as an input', async () => {
    const { dialog } = await setup();
    expect(within(dialog).getByRole('textbox', { name: 'baseUrl in All' })).toHaveProperty(
      'value',
      'http://localhost',
    );
    expect(within(dialog).getByRole('textbox', { name: 'Name of environment prod' })).toBeTruthy();
    expect(within(dialog).queryByRole('textbox', { name: 'token in prod' })).toBeNull();
    expect(within(dialog).getByText(/token in prod, locked/)).toBeTruthy();
  });

  it('saves a changed cell and a new environment, then says so', async () => {
    const { dialog, user, save, onsaved } = await setup();
    const save$ = within(dialog).getByRole('button', { name: 'Save' });
    expect(save$).toHaveProperty('disabled', true);
    await user.type(within(dialog).getByRole('textbox', { name: 'baseUrl in dev' }), 'http://dev');
    expect(within(dialog).getByText('1 change not saved.')).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Add environment' }));
    expect(within(dialog).getByText('Name the new environment.')).toBeTruthy();
    await user.type(
      within(dialog).getByRole('textbox', { name: 'Name of the new environment' }),
      'qa',
    );
    await user.click(save$);
    const edits: readonly PointerEdit[] = save.mock.calls[0]?.[0] ?? [];
    expect(edits).toEqual([
      { pointer: '/profiles/0/vars/baseUrl', op: 'set', value: 'http://dev' },
      { pointer: '/profiles/-', op: 'insert', value: { id: 'qa' } },
    ]);
    expect(save.mock.calls[0]?.[1]).toBe('d1');
    expect(onsaved).toHaveBeenCalledOnce();
    expect(within(dialog).getByText('Saved. The project checks clean.')).toBeTruthy();
  });

  it('adds a variable row by name, and says why a bad name will not do', async () => {
    const { dialog, user, manager } = await setup();
    const field = within(dialog).getByRole('textbox', { name: 'New variable name' });
    await user.type(field, 'baseUrl');
    await user.click(within(dialog).getByRole('button', { name: 'Add variable' }));
    expect(within(dialog).getByText('There is a variable baseUrl already.')).toBeTruthy();
    await user.clear(field);
    await user.type(field, 'ordersUrl{Enter}');
    expect(manager.draft?.vars).toEqual(['baseUrl', 'token', 'ordersUrl']);
    expect(manager.draft?.cells[cellKey('ordersUrl', 'base')]).toBeUndefined();
    expect(within(dialog).getByRole('textbox', { name: 'ordersUrl in All' })).toBeTruthy();
  });
});
