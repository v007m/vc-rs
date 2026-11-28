import { render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { spaces } from '#lib/shell/spaces.ts';
import HelpScreen from './HelpScreen.svelte';

const headings = (): string[] =>
  screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent ?? '');

describe('HelpScreen (D764)', () => {
  it('shows every group with each entry’s name, what it does and how to reach it', () => {
    render(HelpScreen);
    expect(headings()).toEqual([
      'Around every screen',
      'Client',
      'Tests',
      'Runs',
      'Agents',
      'Settings',
      'Keyboard shortcuts',
    ]);
    const client = screen.getByRole('region', { name: 'Client' });
    expect(within(client).getByText('Client without a project')).toBeTruthy();
    expect(within(client).getByText(/^Send requests in any folder/)).toBeTruthy();
    expect(within(client).getByText('Rail → Client, or ⌘1.')).toBeTruthy();
  });

  it('narrows to the matching entries, and says when nothing matches', async () => {
    const user = userEvent.setup();
    render(HelpScreen);
    const filter = screen.getByRole('searchbox', { name: 'Filter help' });
    await user.type(filter, 'swap');
    expect(headings()).toEqual(['Runs']);
    expect(screen.getAllByRole('term').map((t) => t.textContent)).toEqual(['Compare']);
    await user.clear(filter);
    await user.type(filter, 'nothing like this');
    expect(screen.queryAllByRole('heading', { level: 2 })).toEqual([]);
    expect(screen.getByRole('status').textContent).toContain('Nothing in Help matches');
    await user.click(screen.getByRole('button', { name: 'Clear filter' }));
    expect(headings()).toHaveLength(7);
  });

  it('is listed in Settings › This app', () => {
    const settings = spaces.find((space) => space.key === 'settings');
    const app = settings?.sections.find((section) => section.id === 'app');
    expect(app?.views.map((v) => [v.route, v.label])).toContainEqual(['/settings/help', 'Help']);
  });
});
