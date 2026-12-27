import { describe, expect, it } from 'vitest';
import { guardUnsaved, hasUnsaved, installUnsavedGuard } from './unsaved.ts';

type ShellWindow = Window & { __vcUnsaved?: () => boolean; __vcDiscard?: () => void };

/** Dispatches `beforeunload` on `window`; whether the page asked to stay. */
function unloadAsks(): boolean {
  const event = new Event('beforeunload', { cancelable: true });
  window.dispatchEvent(event);
  return event.defaultPrevented;
}

describe('the unsaved guard', () => {
  it('answers the shell and asks before unloading only while a screen holds edits', () => {
    let dirty = false;
    const uninstall = installUnsavedGuard();
    const unguard = guardUnsaved(() => dirty);
    const shell = window as ShellWindow;
    expect([shell.__vcUnsaved?.(), unloadAsks()]).toEqual([false, false]);
    dirty = true;
    expect([hasUnsaved(), shell.__vcUnsaved?.(), unloadAsks()]).toEqual([true, true, true]);
    unguard();
    expect([hasUnsaved(), unloadAsks()]).toEqual([false, false]);
    uninstall();
    expect(shell.__vcUnsaved).toBeUndefined();
  });

  it('does not ask again once the shell discarded the edits', () => {
    const uninstall = installUnsavedGuard();
    const unguard = guardUnsaved(() => true);
    (window as ShellWindow).__vcDiscard?.();
    expect(unloadAsks()).toBe(false);
    expect((window as ShellWindow).__vcUnsaved?.()).toBe(true);
    unguard();
    uninstall();
    expect((window as ShellWindow).__vcDiscard).toBeUndefined();
  });
});
