import { describe, expect, it } from 'vitest';
import { workspaceAsk, workspaceItems } from './shell.ts';

describe('workspace switcher items (D1712)', () => {
  it('lists the Scratch Pad, recent projects, Open and New in the desktop', () => {
    const items = workspaceItems({
      scratchpad: false,
      shell: 'desktop',
      recent: [{ name: 'shop', path: '~/code/shop' }],
    });
    expect(items.map((item) => item.label)).toEqual([
      'Scratch Pad',
      'shop',
      'Open project…',
      'New project…',
    ]);
    expect(items[1]?.meta).toBe('~/code/shop');
    expect(items.map((item) => workspaceAsk(item.id))).toEqual([
      'scratchpad',
      { recent: 0 },
      'open-project',
      'new-project',
    ]);
  });

  it('cannot reopen the Scratch Pad it is in, and only explains in a browser', () => {
    expect(workspaceItems({ scratchpad: true, shell: 'desktop', recent: [] })[0]?.disabled).toBe(
      true,
    );
    const browser = workspaceItems({ scratchpad: true, shell: 'browser', recent: [] });
    expect(browser.map((item) => item.id)).toEqual(['how']);
    expect(workspaceAsk('how')).toBeUndefined();
    expect(workspaceAsk('recent:x')).toBeUndefined();
  });
});
