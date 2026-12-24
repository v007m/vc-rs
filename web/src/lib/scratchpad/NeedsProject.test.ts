import { fireEvent, render, screen } from '@testing-library/svelte';
import { Code, ConnectError } from '@connectrpc/connect';
import { describe, expect, it, vi } from 'vitest';
import { ShellAction } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import NeedsProject from './NeedsProject.svelte';
import { shellPort, type ShellPort } from './shell.ts';

describe('NeedsProject', () => {
  it('asks the desktop shell to open or create a project, never with a path (D1686, D1687)', async () => {
    const port = vi.fn<ShellPort>(() => Promise.resolve(undefined));
    render(NeedsProject, { shell: 'desktop', port });
    expect(screen.getByRole('heading', { name: 'Tests need a project' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'New project…' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Open project…' }));
    expect(port.mock.calls).toEqual([['new-project'], ['open-project']]);
    expect(
      screen.getByRole('link', { name: 'Back to the Client (⌘1)' }).getAttribute('href'),
    ).toMatch(/\/client$/);
  });

  it('shows the commands in a browser, which cannot show a folder picker', () => {
    const port = vi.fn<ShellPort>();
    render(NeedsProject, { shell: 'browser', port });
    expect(screen.queryByRole('button', { name: 'Open project…' })).toBeNull();
    expect(screen.getByText('vc ui --project ~/code/shop')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Copy vc init' })).toBeTruthy();
  });
});

describe('shellPort', () => {
  it('sends an action, a recent index and a view, and says when no shell listens', async () => {
    const requestShell = vi.fn(() => Promise.resolve({}));
    const port = shellPort({ requestShell } as never);
    expect(await port('open-project', '/client?import=scratchpad')).toBeUndefined();
    await port({ recent: 2 });
    expect(requestShell.mock.calls).toEqual([
      [{ action: ShellAction.OPEN_PROJECT, thenView: '/client?import=scratchpad' }],
      [{ action: ShellAction.OPEN_RECENT, recent: 2, thenView: undefined }],
    ]);
    const none = shellPort({
      requestShell: () => Promise.reject(new ConnectError('no shell', Code.Unimplemented)),
    } as never);
    expect(await none('new-project')).toBe('Only the desktop app can open a project from here.');
  });
});
