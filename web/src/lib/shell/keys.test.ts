import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  cycleRegion,
  holdDelay,
  isApple,
  isHelpKey,
  isPaletteKey,
  modAria,
  modHint,
  typesText,
  watchModifier,
} from './keys.ts';

describe('modifier hints', () => {
  it('reads Apple platforms from the platform string, then the user agent', () => {
    expect(isApple({ platform: 'MacIntel', userAgent: '' })).toBe(true);
    expect(isApple({ platform: '', userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0)' })).toBe(
      true,
    );
    expect(isApple({ platform: 'Win32', userAgent: 'Mozilla/5.0 (Windows NT 10.0)' })).toBe(false);
    expect(isApple(undefined)).toBe(false);
  });

  it('writes ⌘K on Apple and Ctrl+K elsewhere, in text and for aria-keyshortcuts', () => {
    expect([modHint('K', true), modHint('K', false)]).toEqual(['⌘K', 'Ctrl+K']);
    expect([modAria('1', true), modAria(',', false)]).toEqual(['Meta+1', 'Control+Comma']);
  });

  it('opens the palette on ⌘K or Ctrl+K only', () => {
    const key = { key: 'k', metaKey: false, ctrlKey: false, altKey: false, shiftKey: false };
    expect(isPaletteKey({ ...key, metaKey: true })).toBe(true);
    expect(isPaletteKey({ ...key, ctrlKey: true, key: 'K' })).toBe(true);
    expect(isPaletteKey(key)).toBe(false);
    expect(isPaletteKey({ ...key, metaKey: true, shiftKey: true })).toBe(false);
  });
});

describe('isHelpKey', () => {
  function pressOn(target: HTMLElement, over: Partial<KeyboardEventInit> = {}): boolean {
    let seen = false;
    target.addEventListener('keydown', (event) => (seen = isHelpKey(event)), { once: true });
    target.dispatchEvent(new KeyboardEvent('keydown', { key: '?', bubbles: true, ...over }));
    return seen;
  }

  it('opens Help on ? from the page, never with a modifier or another key (D764)', () => {
    const button = document.body.appendChild(document.createElement('button'));
    expect(pressOn(button)).toBe(true);
    expect(pressOn(button, { metaKey: true })).toBe(false);
    expect(pressOn(button, { key: '/' })).toBe(false);
    button.remove();
  });

  it('leaves ? to a text field, an editable area or an open dialog', () => {
    const input = document.body.appendChild(document.createElement('input'));
    const dialog = document.body.appendChild(document.createElement('dialog'));
    dialog.setAttribute('open', '');
    const inDialog = dialog.appendChild(document.createElement('button'));
    expect(pressOn(input)).toBe(false);
    expect(pressOn(inDialog)).toBe(false);
    input.remove();
    dialog.remove();
  });

  it('leaves ? to a select', () => {
    const select = document.body.appendChild(document.createElement('select'));
    expect(pressOn(select)).toBe(false);
    select.remove();
  });

  it('leaves ? to a menu, list box or popover that has focus', () => {
    for (const owner of ['[role="menu"]', '[role="listbox"]', '[popover]']) {
      const host = document.body.appendChild(document.createElement('div'));
      if (owner === '[popover]') host.setAttribute('popover', '');
      else host.setAttribute('role', owner.slice(7, -2));
      const item = host.appendChild(document.createElement('button'));
      expect(pressOn(item)).toBe(false);
      host.remove();
    }
  });
});

describe('watchModifier', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  function press(target: EventTarget, type: string, key: string): void {
    target.dispatchEvent(new KeyboardEvent(type, { key }));
  }

  it('shows the hints after the modifier is held alone, and hides them on release', () => {
    const target = new EventTarget();
    const seen: boolean[] = [];
    const stop = watchModifier(target, (held) => seen.push(held), true);
    press(target, 'keydown', 'Meta');
    vi.advanceTimersByTime(holdDelay - 1);
    expect(seen).toEqual([]);
    press(target, 'keydown', 'Meta'); // key repeat does not restart the wait
    vi.advanceTimersByTime(1);
    expect(seen).toEqual([true]);
    press(target, 'keyup', 'Meta');
    expect(seen).toEqual([true, false]);
    stop();
  });

  it('never shows them when another key joins the modifier (a shortcut, not a hold)', () => {
    const target = new EventTarget();
    const seen: boolean[] = [];
    watchModifier(target, (held) => seen.push(held), false);
    press(target, 'keydown', 'Control');
    press(target, 'keydown', '1');
    vi.advanceTimersByTime(holdDelay * 2);
    expect(seen).toEqual([]);
  });

  it('stops watching when told to', () => {
    const target = new EventTarget();
    const seen: boolean[] = [];
    watchModifier(target, (held) => seen.push(held), true)();
    press(target, 'keydown', 'Meta');
    vi.advanceTimersByTime(holdDelay);
    expect(seen).toEqual([]);
  });
});

describe('cycleRegion', () => {
  function regions(): HTMLElement {
    const root = document.createElement('div');
    root.innerHTML = `
      <nav data-region><a href="/a">A</a></nav>
      <aside data-region><button>B</button></aside>
      <footer data-region><span>no control</span></footer>
      <main data-region tabindex="-1"><p>C</p></main>`;
    document.body.append(root);
    return root;
  }

  it('moves to the next region with a control, and wraps', () => {
    const root = regions();
    const [link, button, main] = [
      root.querySelector('a'),
      root.querySelector('button'),
      root.querySelector('main'),
    ];
    link?.focus();
    expect(cycleRegion(root, document.activeElement)).toBe(true);
    expect(document.activeElement).toBe(button);
    cycleRegion(root, document.activeElement);
    expect(document.activeElement).toBe(main);
    cycleRegion(root, document.activeElement);
    expect(document.activeElement).toBe(link);
    root.remove();
  });

  it('goes back with Shift, and starts at an end when focus is outside every region', () => {
    const root = regions();
    cycleRegion(root, document.body, true);
    expect(document.activeElement).toBe(root.querySelector('main'));
    cycleRegion(root, document.activeElement, true);
    expect(document.activeElement).toBe(root.querySelector('button'));
    root.remove();
  });
});

describe('typesText', () => {
  it('is a text field, a text area or an editable area, at any depth', () => {
    const editable = document.createElement('div');
    editable.setAttribute('contenteditable', 'true');
    const inside = editable.appendChild(document.createElement('span'));
    const plain = document.createElement('div');
    plain.setAttribute('contenteditable', '');
    const off = document.createElement('div');
    off.setAttribute('contenteditable', 'false');
    const made = (tag: string) => document.createElement(tag);
    const typed = [made('input'), made('textarea'), editable, inside, plain];
    for (const target of typed) expect(typesText(target), target.outerHTML).toBe(true);
    for (const target of [made('button'), made('select'), made('div'), off])
      expect(typesText(target), target.outerHTML).toBe(false);
    expect(typesText(null)).toBe(false);
    expect(typesText(document)).toBe(false);
  });
});
