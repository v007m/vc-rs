import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { tick } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import type { Explained, SettingsPort } from '#lib/settings/port.ts';
import { ProjectStatus } from '#lib/shell/project.svelte.ts';
import { fakeEngine } from '#lib/testing/engine.ts';
import EnvPicker from './EnvPicker.svelte';
import type { EnvFilesPort } from './envManager.svelte.ts';
import { gridOf } from './envGrid.ts';
import { EnvVars } from './envVars.svelte.ts';

const explained: Explained = {
  values: [
    { key: 'defaults.timeout', layers: [{ value: '30s', source: 'built-in' }] },
    { key: 'vars.baseUrl', layers: [{ value: 'https://api.example', source: 'profile local' }] },
    { key: 'vars.userToken', layers: [{ value: '••••', source: 'profile local' }] },
    { key: 'vars.timeoutMs', layers: [{ value: '5000', source: 'the user config' }] },
  ],
  notices: [],
};

/** A row's cells, each trimmed, joined by one space. */
const cells = (row: HTMLElement) =>
  [...row.children].map((cell) => cell.textContent?.replace(/\s+/g, ' ').trim()).join(' ');

async function setup(
  profiles = ['local', 'staging', 'prod'],
  defaultProfile: string | null = 'local',
  files?: EnvFilesPort,
) {
  const project = new ProjectStatus(
    fakeEngine({ getProject: () => ({ profiles, defaultProfile: defaultProfile ?? undefined }) }),
  );
  await project.load();
  const explain = vi.fn<SettingsPort['explain']>().mockResolvedValue(explained);
  const env = new EnvVars({ explain });
  render(EnvPicker, { project, env, files });
  const user = userEvent.setup();
  const pill = screen.getByRole('button', { name: /^Env/ });
  return { project, explain, user, pill };
}

const popover = () => screen.getByRole('dialog', { name: 'Environment' });

describe('EnvPicker', () => {
  it('opens from the pill with the profiles, the default and the active one ticked', async () => {
    const { user, pill, explain } = await setup();
    expect(pill.querySelector('.tint-dot')?.getAttribute('data-p')).toBe('local');
    expect(pill.getAttribute('aria-expanded')).toBe('false');
    expect(pill.textContent).toContain('local');
    await user.click(pill);
    expect(pill.getAttribute('aria-expanded')).toBe('true');
    const options = within(popover()).getAllByRole('option');
    expect(options.map((o) => o.textContent?.replace(/\s+/g, ' ').trim())).toEqual([
      'local default',
      'staging',
      'prod LIVE · PROD',
    ]);
    expect(options.map((o) => o.getAttribute('aria-selected'))).toEqual(['true', 'false', 'false']);
    expect(explain).toHaveBeenCalledWith(['local']);
  });

  it('shows the active vars with their layer, secrets masked, and counts the Globals', async () => {
    const { user, pill } = await setup();
    await user.click(pill);
    const rows = await within(popover()).findAllByRole('row');
    expect(rows.map(cells)).toEqual([
      'Name Value Layer',
      'baseUrl https://api.example local',
      'userToken secret, masked:•••• local',
      'timeoutMs 5000 Globals',
    ]);
    expect(within(popover()).getByText('1 var, every project')).toBeTruthy();
    const link = within(popover()).getByRole('link', { name: 'Edit in Your settings' });
    expect(link.getAttribute('href')).toBe('/settings/user');
  });

  it('picks a profile, explains again under it, and marks a prod pill live', async () => {
    const { user, pill, project, explain } = await setup();
    await user.click(pill);
    await user.click(within(popover()).getByRole('option', { name: /prod/ }));
    expect(project.profile).toBe('prod');
    expect(explain).toHaveBeenLastCalledWith(['prod']);
    expect(pill.classList.contains('is-live')).toBe(true);
    expect(pill.textContent).toContain('live data');
  });

  it('finds an environment by name, and says when none matches', async () => {
    const { user, pill } = await setup();
    await user.click(pill);
    await user.type(
      within(popover()).getByRole('searchbox', { name: 'Find an environment' }),
      'STA',
    );
    expect(
      within(popover())
        .getAllByRole('option')
        .map((o) => o.textContent?.trim()),
    ).toEqual(['staging']);
    await user.type(within(popover()).getByRole('searchbox'), 'x');
    expect(within(popover()).getByText('No environment matches “STAx”.')).toBeTruthy();
  });

  it('stacks a layer from Add layer and removes it with its ×', async () => {
    const { user, pill, project, explain } = await setup();
    await user.click(pill);
    await user.click(within(popover()).getByRole('button', { name: 'Add layer' }));
    await user.click(screen.getByRole('menuitem', { name: 'staging' }));
    expect(project.active).toEqual(['local', 'staging']);
    expect(pill.textContent).toContain('local + staging');
    expect(explain).toHaveBeenLastCalledWith(['local', 'staging']);
    await user.click(within(popover()).getByRole('button', { name: 'Remove layer staging' }));
    expect(project.active).toEqual(['local']);
  });

  it('opens and closes on ⌘E or Ctrl+E, and closes on Escape', async () => {
    const { pill } = await setup();
    const mod = /Mac/i.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true };
    await fireEvent.keyDown(window, { code: 'KeyE', ...mod });
    await tick();
    expect(pill.getAttribute('aria-expanded')).toBe('true');
    await fireEvent.keyDown(window, { key: 'Escape' });
    await tick();
    expect(screen.queryByRole('dialog', { name: 'Environment' })).toBeNull();
  });

  it('explains the merged config: every key with the layer that set it', async () => {
    const { user, pill } = await setup();
    await user.click(pill);
    await within(popover()).findAllByRole('row');
    await user.click(within(popover()).getByRole('button', { name: 'Explain merged config' }));
    const dialog = screen.getByRole('dialog', { name: 'Merged config · local' });
    const rows = within(dialog).getAllByRole('row').map(cells);
    expect(rows).toContain('defaults.timeout 30s built-in');
    expect(rows).toContain('vars.timeoutMs 5000 the user config');
  });

  it('says where environments live when the folder has none', async () => {
    const { user, pill } = await setup([], null);
    expect(pill.textContent).toContain('—');
    expect(pill.querySelector('.tint-dot')).toBeNull();
    await user.click(pill);
    expect(within(popover()).getByText('No environments')).toBeTruthy();
    expect(within(popover()).getByRole('link', { name: 'Set up this folder' })).toBeTruthy();
  });

  it('opens Manage environments when the config can be written, and only then', async () => {
    const { user, pill } = await setup();
    await user.click(pill);
    expect(within(popover()).queryByRole('button', { name: 'Manage environments…' })).toBeNull();
  });

  it('reads the grid afresh as Manage environments opens', async () => {
    const open = vi.fn(async () => ({ grid: gridOf(['local'], explained.values), digest: 'd' }));
    const files: EnvFilesPort = { open, save: vi.fn() };
    const { user, pill } = await setup(undefined, undefined, files);
    await user.click(pill);
    await user.click(within(popover()).getByRole('button', { name: 'Manage environments…' }));
    expect(open).toHaveBeenCalledOnce();
    const dialog = screen.getByRole('dialog', { name: 'Manage environments' });
    expect(await within(dialog).findByRole('textbox', { name: 'baseUrl in local' })).toBeTruthy();
  });
});
