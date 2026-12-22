import { describe, expect, it, vi } from 'vitest';
import {
  listenNativeCommands,
  nativeCommandEvent,
  paletteCommand,
  runNativeCommand,
} from './nativeCommands.ts';
import type { PaletteItem } from './palette.ts';

const items: PaletteItem[] = [
  { id: 'runs:/runs', label: 'All runs', group: 'Runs', href: '/runs' },
  { id: 'theme:dark', label: 'Theme: Dark', group: 'Appearance', run: vi.fn() },
];

function targets() {
  return { navigate: vi.fn(), openPalette: vi.fn() };
}

describe('runNativeCommand', () => {
  it('opens the screen of a screen item', () => {
    const to = targets();
    expect(runNativeCommand('runs:/runs', items, to)).toBe(true);
    expect(to.navigate).toHaveBeenCalledWith('/runs');
  });

  it('runs the action of an action item', () => {
    const to = targets();
    expect(runNativeCommand('theme:dark', items, to)).toBe(true);
    expect(items[1]?.run).toHaveBeenCalledOnce();
    expect(to.navigate).not.toHaveBeenCalled();
  });

  it('opens the palette', () => {
    const to = targets();
    expect(runNativeCommand(paletteCommand, items, to)).toBe(true);
    expect(to.openPalette).toHaveBeenCalledOnce();
  });

  it('ignores an unknown ID and a detail that is not text', () => {
    const to = targets();
    for (const id of ['runs:/nowhere', '', 42, undefined, { id: 'runs:/runs' }]) {
      expect(runNativeCommand(id, items, to)).toBe(false);
    }
    expect(to.navigate).not.toHaveBeenCalled();
    expect(to.openPalette).not.toHaveBeenCalled();
  });
});

describe('listenNativeCommands', () => {
  it('hands on each event detail until removed', () => {
    const target = new EventTarget();
    const run = vi.fn();
    const remove = listenNativeCommands(target, run);
    target.dispatchEvent(new CustomEvent(nativeCommandEvent, { detail: 'runs:/runs' }));
    target.dispatchEvent(new Event(nativeCommandEvent));
    remove();
    target.dispatchEvent(new CustomEvent(nativeCommandEvent, { detail: 'theme:dark' }));
    expect(run.mock.calls).toEqual([['runs:/runs'], [undefined]]);
  });
});
