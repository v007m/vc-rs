import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { AuthTest } from '#lib/settings/authTest.svelte.ts';
import AuthPane from './AuthPane.svelte';
import { Code, ConnectError } from '@connectrpc/connect';
import type { AuthConfigPort, ClientSecrets } from './newAuth.svelte.ts';
import type { Secret, SecretHolds, SecretSink } from './secretSink.ts';

const VALUE = 'pw-41d7-never-shown';

function setup(holds: SecretHolds = 'values') {
  let auths = ['shopToken'];
  const auth = new AuthTest({
    auths: vi.fn(async () => auths),
    test: vi.fn(async () => ({ api: '', headers: [], query: [], cookies: [] })),
  });
  const sink: SecretSink = {
    holds,
    names: vi.fn(async () => []),
    keep: vi.fn(async (secrets: readonly Secret[], kept?: (name: string) => void) => {
      secrets.forEach(({ name }) => kept?.(name));
      return holds === 'values' ? 'Stored PARTNER_PASSWORD.' : 'Declared it.';
    }),
    release: vi.fn(async () => {}),
  };
  const config: AuthConfigPort = {
    read: vi.fn(async () => ({
      path: 'vibranium.config.yaml',
      text: 'auth:\n  - id: shopToken\n',
      digest: 'd1',
    })),
    preview: vi.fn(async () => {}),
    write: vi.fn(async () => {
      auths = [...auths, 'partner'];
    }),
  };
  const secrets: ClientSecrets = { sink, config };
  render(AuthPane, { value: '', auth, secrets });
  return { sink, config, auth, user: userEvent.setup() };
}

const select = () => screen.getByRole<HTMLSelectElement>('combobox', { name: 'Auth' });

describe('AuthPane New auth… (D1726)', () => {
  it('opens the form from the select, keeping the auth picked before', async () => {
    const { user } = setup();
    await user.selectOptions(select(), 'New auth…');
    expect(screen.getByRole('dialog', { name: 'New auth' })).toBeTruthy();
    expect(select().value).toBe('');
  });

  it('adds a basic auth, its password kept by the sink, and picks it', async () => {
    const { user, sink, config } = setup();
    await user.selectOptions(select(), 'New auth…');
    const dialog = screen.getByRole('dialog', { name: 'New auth' });
    await user.selectOptions(within(dialog).getByRole('combobox', { name: 'Type' }), 'Basic');
    await user.type(within(dialog).getByRole('textbox', { name: 'ID' }), 'partner');
    await user.type(within(dialog).getByRole('textbox', { name: 'Username' }), 'ops');
    const value = within(dialog).getByLabelText('Password value');
    expect(value.getAttribute('type')).toBe('password');
    await user.type(value, VALUE);
    const name = within(dialog).getByRole<HTMLInputElement>('textbox', {
      name: 'Password secret name',
    });
    expect(name.value).toBe('PARTNER_PASSWORD');
    await user.click(within(dialog).getByRole('button', { name: 'Add auth' }));
    expect(sink.keep).toHaveBeenCalledWith(
      [{ name: 'PARTNER_PASSWORD', value: VALUE }],
      expect.any(Function),
    );
    expect(config.write).toHaveBeenCalledWith(
      [
        {
          pointer: '/auth/-',
          op: 'insert',
          value: {
            id: 'partner',
            type: 'basic',
            username: 'ops',
            password: '${secret.PARTNER_PASSWORD}',
          },
        },
      ],
      'd1',
    );
    expect(screen.queryByRole('dialog', { name: 'New auth' })).toBeNull();
    await vi.waitFor(() => expect(select().value).toBe('partner'));
    expect(screen.getByText('Added the auth partner. Stored PARTNER_PASSWORD.')).toBeTruthy();
    expect(document.body.innerHTML).not.toContain(VALUE);
  });

  it('in a project asks for each secret’s name only', async () => {
    const { user } = setup('names');
    await user.selectOptions(select(), 'New auth…');
    const dialog = screen.getByRole('dialog', { name: 'New auth' });
    expect(within(dialog).queryByLabelText('Token value')).toBeNull();
    expect(within(dialog).getByRole('textbox', { name: 'Token secret name' })).toBeTruthy();
    expect(
      within(dialog).getByText(/its value goes in \.env or your secrets provider/),
    ).toBeTruthy();
  });

  it('keeps the Add button off while the form says what is missing, and Cancel forgets it', async () => {
    const { user, sink } = setup();
    await user.selectOptions(select(), 'New auth…');
    const dialog = screen.getByRole('dialog', { name: 'New auth' });
    const add = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Add auth' });
    expect(add.disabled).toBe(true);
    await vi.waitFor(() =>
      expect(within(dialog).getByRole('status').textContent).toBe(
        'Give the auth a camelCase ID, such as shopToken.',
      ),
    );
    await user.type(within(dialog).getByLabelText('Token value'), VALUE);
    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('dialog', { name: 'New auth' })).toBeNull();
    expect(sink.keep).not.toHaveBeenCalled();
  });

  it('keeps Cancel and Escape from closing the form while it adds, so nothing is cleared', async () => {
    const { user, sink, config } = setup();
    let stored = () => {};
    vi.mocked(sink.keep).mockReturnValueOnce(
      new Promise((resolve) => {
        stored = () => resolve('Stored SHOP_TOKEN.');
      }),
    );
    await user.selectOptions(select(), 'New auth…');
    const dialog = screen.getByRole('dialog', { name: 'New auth' });
    await user.type(within(dialog).getByRole('textbox', { name: 'ID' }), 'shop');
    await user.type(within(dialog).getByLabelText('Token value'), VALUE);
    const add = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Add auth' });
    await vi.waitFor(() => expect(add.disabled).toBe(false));
    await user.click(add);
    await vi.waitFor(() => expect(sink.keep).toHaveBeenCalled());
    const cancel = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Cancel' });
    expect(cancel.disabled).toBe(true);
    await fireEvent(dialog, new Event('cancel', { cancelable: true }));
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));
    expect(screen.getByRole('dialog', { name: 'New auth' })).toBe(dialog);
    expect(dialog.classList.contains('is-closing')).toBe(false);
    stored();
    await vi.waitFor(() => expect(screen.queryByRole('dialog', { name: 'New auth' })).toBeNull());
    const written = JSON.stringify(vi.mocked(config.write).mock.calls);
    expect(written).toContain('${secret.SHOP_TOKEN}');
  });

  it('after a failed write, opens again with the stored secret to use, left empty (D1856)', async () => {
    const { user, sink, config } = setup();
    vi.mocked(config.write).mockRejectedValueOnce(new ConnectError('moved', Code.Aborted));
    await user.selectOptions(select(), 'New auth…');
    let dialog = screen.getByRole('dialog', { name: 'New auth' });
    await user.type(within(dialog).getByRole('textbox', { name: 'ID' }), 'shop');
    await user.type(within(dialog).getByLabelText('Token value'), VALUE);
    await user.click(within(dialog).getByRole('button', { name: 'Add auth' }));
    await vi.waitFor(() => expect(within(dialog).getByRole('alert')).toBeTruthy());
    expect(within(dialog).getByRole('alert').textContent).toContain(
      'SHOP_TOKEN is stored; leave its value empty to use it when you try again.',
    );
    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    vi.mocked(sink.names).mockResolvedValue(['SHOP_TOKEN']);
    await user.selectOptions(select(), 'New auth…');
    dialog = screen.getByRole('dialog', { name: 'New auth' });
    await user.type(within(dialog).getByRole('textbox', { name: 'ID' }), 'shop');
    const add = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Add auth' });
    await vi.waitFor(() => expect(add.disabled).toBe(false));
    const value = within(dialog).getByLabelText<HTMLInputElement>('Token value');
    expect([value.value, value.placeholder]).toEqual(['', 'Stored; leave empty to use it']);
    await user.click(add);
    await vi.waitFor(() => expect(screen.queryByRole('dialog', { name: 'New auth' })).toBeNull());
    expect([
      vi.mocked(sink.keep).mock.calls.length,
      vi.mocked(config.write).mock.calls.length,
    ]).toEqual([1, 2]);
  });

  it('keeps Add off until the config is read (D1847)', async () => {
    const { user, config } = setup();
    let done = () => {};
    vi.mocked(config.read).mockReturnValueOnce(
      new Promise((resolve) => {
        done = () => resolve({ path: 'vibranium.config.yaml', text: '', digest: 'd1' });
      }),
    );
    await user.selectOptions(select(), 'New auth…');
    const dialog = screen.getByRole('dialog', { name: 'New auth' });
    await user.type(within(dialog).getByRole('textbox', { name: 'ID' }), 'partner');
    await user.type(within(dialog).getByLabelText('Token value'), VALUE);
    const add = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Add auth' });
    expect([add.disabled, within(dialog).getByRole('status').textContent]).toEqual([
      true,
      'Reading the config…',
    ]);
    done();
    await vi.waitFor(() => expect(add.disabled).toBe(false));
  });

  it('offers no New auth… without a place to keep secrets', () => {
    render(AuthPane, { value: '' });
    expect(within(select()).queryByRole('option', { name: 'New auth…' })).toBeNull();
  });
});
