import { render, screen } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import ScratchPanel from './ScratchPanel.svelte';
import { ScratchTab } from './scratch.svelte.ts';

describe('ScratchPanel', () => {
  it('shows a body placeholder that reads a var by its full template name', async () => {
    const tab = new ScratchTab({} as never, 'scratch-1');
    render(ScratchPanel, { tab });
    await userEvent.click(screen.getByRole('tab', { name: 'Body' }));
    const body = screen.getByRole('textbox', { name: 'Body' });
    expect(body.getAttribute('placeholder')).toBe('{ "name": "${var.userName}" }');
  });
});
