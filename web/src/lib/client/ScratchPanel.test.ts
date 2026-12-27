import { render, screen } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import ScratchPanel from './ScratchPanel.svelte';
import { ScratchTab } from './scratch.svelte.ts';
import { noSeams } from './seams.ts';
import { ClientSession } from './session.svelte.ts';

function shown(): { tab: ScratchTab; user: ReturnType<typeof userEvent.setup> } {
  const client = new ClientSession({} as never, noSeams);
  const tab = client.scratch();
  render(ScratchPanel, { client, tab });
  return { tab, user: userEvent.setup() };
}

describe('ScratchPanel', () => {
  it('shows a JSON body placeholder that reads a var by its full template name', async () => {
    const { user } = shown();
    await user.click(screen.getByRole('tab', { name: 'Body' }));
    await user.click(screen.getByRole('button', { name: 'JSON' }));
    const body = screen.getByRole('textbox', { name: 'JSON body' });
    expect(body.getAttribute('placeholder')).toBe('{ "name": "${var.userName}" }');
  });

  it('sends form fields URL-encoded with their content type, and keeps files for saved requests', async () => {
    const { tab, user } = shown();
    tab.url = 'https://api.test/login';
    await user.click(screen.getByRole('tab', { name: 'Body' }));
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Multipart' }).disabled).toBe(
      true,
    );
    await user.click(screen.getByRole('button', { name: 'Form' }));
    await user.click(screen.getByRole('button', { name: 'Add Form field' }));
    await user.type(screen.getByRole('textbox', { name: 'Form field name' }), 'q');
    await user.type(screen.getByRole('textbox', { name: 'q value' }), 'a b');
    expect(tab.request.body).toBe('q=a%20b');
    expect(tab.request.headers).toContainEqual([
      'content-type',
      'application/x-www-form-urlencoded',
    ]);
  });

  it('shows Vars once the request uses one, and sends them like --var', async () => {
    const { tab, user } = shown();
    expect(screen.queryByRole('tab', { name: /^Vars/ })).toBeNull();
    tab.url = '${var.baseUrl}/users';
    await user.click(await screen.findByRole('tab', { name: /^Vars/ }));
    expect(screen.getByText('This request uses ${var.baseUrl}.')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Add var' }));
    await user.type(screen.getByRole('textbox', { name: 'Var name' }), 'baseUrl');
    await user.type(screen.getByRole('textbox', { name: 'Var value' }), 'http://localhost:7421');
    expect(tab.request.vars).toEqual(['baseUrl=http://localhost:7421']);
  });

  it('picks an auth by name and sends it, inheriting by default (D1698)', async () => {
    const { tab, user } = shown();
    await user.click(screen.getByRole('tab', { name: 'Auth' }));
    expect(tab.request.auth).toBeUndefined();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Auth' }), 'none');
    expect(tab.request.auth).toBe('none');
  });
});
