import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { Row } from './apiForm.ts';
import RowsEditor from './RowsEditor.svelte';
import type { SecretHolds, SecretSink } from './secretSink.ts';

const VALUE = 'key-77aa-never-kept';

function setup(holds: SecretHolds = 'values', stored: string[] = []) {
  const rows: Row[] = $state([
    { name: 'x-api-key', value: VALUE, on: true },
    { name: 'accept', value: '${var.accept}', on: true },
    { name: 'x-empty', value: '', on: true },
  ]);
  const sink: SecretSink = {
    holds,
    names: vi.fn(async () => stored),
    keep: vi.fn(async () =>
      holds === 'values' ? 'Stored X_API_KEY in your OS keychain.' : 'Declared X_API_KEY.',
    ),
    release: vi.fn(async () => {}),
  };
  render(RowsEditor, {
    rows,
    noun: 'Header',
    empty: 'No headers.',
    onadd: () => {},
    onremove: () => {},
    lock: sink,
  });
  return { rows, sink, user: userEvent.setup() };
}

describe('RowsEditor header lock (§3.4, D1726)', () => {
  it('offers Lock only on a typed value', () => {
    setup();
    expect(screen.getByRole('button', { name: 'Lock x-api-key' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Lock accept' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Lock x-empty' })).toBeNull();
  });

  it('in the Scratch Pad stores the value and puts its reference in the row', async () => {
    const { rows, sink, user } = setup();
    await user.click(screen.getByRole('button', { name: 'Lock x-api-key' }));
    const dialog = screen.getByRole('dialog', { name: 'Lock x-api-key' });
    const name = within(dialog).getByRole<HTMLInputElement>('textbox', { name: 'Secret name' });
    expect(name.value).toBe('X_API_KEY');
    await user.click(within(dialog).getByRole('button', { name: 'Store and lock' }));
    expect(sink.keep).toHaveBeenCalledWith([{ name: 'X_API_KEY', value: VALUE }]);
    expect(rows[0]?.value).toBe('${secret.X_API_KEY}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByRole('status').textContent?.trim()).toBe(
      'Stored X_API_KEY in your OS keychain.',
    );
    expect(screen.queryByRole('link', { name: 'Open Settings › Secrets' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Lock x-api-key' })).toBeNull();
  });

  it('refuses a name the keychain holds, keeping the value in the row (D1843)', async () => {
    const { rows, sink, user } = setup('values', ['X_API_KEY']);
    await user.click(screen.getByRole('button', { name: 'Lock x-api-key' }));
    const dialog = screen.getByRole('dialog', { name: 'Lock x-api-key' });
    await user.click(within(dialog).getByRole('button', { name: 'Store and lock' }));
    expect(within(dialog).getByRole('alert').textContent).toBe(
      'X_API_KEY is a Scratch Pad secret already: pick another name, or replace its value in Your settings.',
    );
    expect(sink.keep).not.toHaveBeenCalled();
    expect(rows[0]?.value).toBe(VALUE);
  });

  it('disables the lock for a bad name', async () => {
    const { user } = setup();
    await user.click(screen.getByRole('button', { name: 'Lock x-api-key' }));
    const dialog = screen.getByRole('dialog', { name: 'Lock x-api-key' });
    const name = within(dialog).getByRole('textbox', { name: 'Secret name' });
    await user.clear(name);
    await user.type(name, '1KEY');
    const lock = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Store and lock' });
    expect(lock.disabled).toBe(true);
  });

  it('in a project declares the name, copies the reference and names Settings › Secrets', async () => {
    const { rows, sink, user } = setup('names');
    await user.click(screen.getByRole('button', { name: 'Lock x-api-key' }));
    const dialog = screen.getByRole('dialog', { name: 'Lock x-api-key' });
    await user.click(within(dialog).getByRole('button', { name: 'Lock and copy' }));
    expect(sink.keep).toHaveBeenCalledWith([{ name: 'X_API_KEY', value: '' }]);
    expect(rows[0]?.value).toBe('${secret.X_API_KEY}');
    expect(await navigator.clipboard.readText()).toBe('${secret.X_API_KEY}');
    expect(screen.getByRole('status').textContent?.trim()).toBe(
      'Declared X_API_KEY. Copied. Settings › Secrets shows whether it has a value.',
    );
    expect(screen.queryByRole('link')).toBeNull();
  });

  it('keeps Cancel and Escape from closing the lock while it stores the value', async () => {
    const { rows, sink, user } = setup();
    let stored = () => {};
    vi.mocked(sink.keep).mockReturnValueOnce(
      new Promise((resolve) => {
        stored = () => resolve('Stored X_API_KEY in your OS keychain.');
      }),
    );
    await user.click(screen.getByRole('button', { name: 'Lock x-api-key' }));
    const dialog = screen.getByRole('dialog', { name: 'Lock x-api-key' });
    await user.click(within(dialog).getByRole('button', { name: 'Store and lock' }));
    await vi.waitFor(() => expect(sink.keep).toHaveBeenCalled());
    const cancel = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Cancel' });
    expect(cancel.disabled).toBe(true);
    await fireEvent(dialog, new Event('cancel', { cancelable: true }));
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));
    expect(screen.getByRole('dialog', { name: 'Lock x-api-key' })).toBe(dialog);
    expect(dialog.classList.contains('is-closing')).toBe(false);
    stored();
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(sink.keep).toHaveBeenCalledWith([{ name: 'X_API_KEY', value: VALUE }]);
    expect(rows[0]?.value).toBe('${secret.X_API_KEY}');
  });

  it('writes the reference into the rows as they are now, and none into rows read again', async () => {
    const { rows, sink, user } = setup();
    vi.mocked(sink.keep).mockImplementationOnce(async () => {
      rows.splice(0, rows.length, { name: 'x-api-key', value: VALUE, on: true });
      return 'Stored X_API_KEY in your OS keychain.';
    });
    await user.click(screen.getByRole('button', { name: 'Lock x-api-key' }));
    const dialog = screen.getByRole('dialog', { name: 'Lock x-api-key' });
    await user.click(within(dialog).getByRole('button', { name: 'Store and lock' }));
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(rows).toEqual([{ name: 'x-api-key', value: VALUE, on: true }]);
    expect(screen.getByRole('status').textContent?.trim()).toBe(
      'The header changed while locking; X_API_KEY is stored, put ${secret.X_API_KEY} in the header.',
    );
  });

  it('shows no Lock without a sink', () => {
    render(RowsEditor, {
      rows: [{ name: 'x-api-key', value: VALUE, on: true }],
      noun: 'Header',
      empty: '',
      onadd: () => {},
      onremove: () => {},
    });
    expect(screen.queryByRole('button', { name: /^Lock/ })).toBeNull();
  });
});
