import { fireEvent, render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { shrinkInto } from './anchor.ts';
import Dialog from './Dialog.svelte';

vi.mock('./anchor.ts', async (actual) => ({
  ...(await actual<typeof import('./anchor.ts')>()),
  growFrom: vi.fn(),
  shrinkInto: vi.fn((_frame: HTMLElement, _anchor: unknown, done: () => void) => done()),
}));

const body = createRawSnippet(() => ({ render: () => '<p>Body</p>' }));

function open(closable?: boolean) {
  const onclose = vi.fn();
  render(Dialog, {
    title: 'Busy',
    onclose,
    children: body,
    ...(closable === undefined ? {} : { closable }),
  });
  return { onclose, dialog: screen.getByRole('dialog', { name: 'Busy' }) };
}

describe('Dialog', () => {
  it('shrinks into its anchor and closes on Escape or Close', async () => {
    const { onclose, dialog } = open();
    await fireEvent(dialog, new Event('cancel', { cancelable: true }));
    await fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect([vi.mocked(shrinkInto).mock.calls.length, onclose.mock.calls.length]).toEqual([2, 2]);
  });

  it('while not closable, ignores Escape and Close without starting to shrink', async () => {
    vi.mocked(shrinkInto).mockClear();
    const { onclose, dialog } = open(false);
    const escape = new Event('cancel', { cancelable: true });
    await fireEvent(dialog, escape);
    await fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(escape.defaultPrevented).toBe(true);
    expect([vi.mocked(shrinkInto).mock.calls.length, onclose.mock.calls.length]).toEqual([0, 0]);
    expect(dialog.classList.contains('is-closing')).toBe(false);
  });
});
