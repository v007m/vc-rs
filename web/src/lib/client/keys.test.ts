import { describe, expect, it } from 'vitest';
import { chordHint, clientKey, clientKeyAt, type KeyEventLike } from './keys.ts';

function key(code: string, over: Partial<KeyEventLike> = {}): KeyEventLike {
  return { code, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...over };
}

describe('clientKey (D1701)', () => {
  it('takes ⌘T, ⌘W, ⇧⌘T and ⌃Tab in the desktop', () => {
    const apple = true;
    expect(clientKey(key('KeyT', { metaKey: true }), 'desktop', apple)).toEqual({ action: 'new' });
    expect(clientKey(key('KeyW', { metaKey: true }), 'desktop', apple)).toEqual({
      action: 'close',
    });
    const reopen = key('KeyT', { metaKey: true, shiftKey: true });
    expect(clientKey(reopen, 'desktop', apple)).toEqual({ action: 'reopen' });
    expect(clientKey(key('Tab', { ctrlKey: true }), 'desktop', apple)).toEqual({ action: 'next' });
    const back = key('Tab', { ctrlKey: true, shiftKey: true });
    expect(clientKey(back, 'desktop', apple)).toEqual({ action: 'previous' });
  });

  it('leaves ⌘T and ⌘W to the browser and takes ⌥T, ⌥W, ⇧⌥T and ⌥]/⌥[ there', () => {
    expect(clientKey(key('KeyT', { metaKey: true }), 'browser', true)).toBeUndefined();
    expect(clientKey(key('KeyW', { metaKey: true }), 'browser', true)).toBeUndefined();
    expect(clientKey(key('KeyT', { altKey: true }), 'browser', true)).toEqual({ action: 'new' });
    expect(clientKey(key('KeyW', { altKey: true }), 'browser', true)).toEqual({ action: 'close' });
    const reopen = key('KeyT', { altKey: true, shiftKey: true });
    expect(clientKey(reopen, 'browser', true)).toEqual({ action: 'reopen' });
    expect(clientKey(key('BracketRight', { altKey: true }), 'browser', true)).toEqual({
      action: 'next',
    });
    expect(clientKey(key('BracketLeft', { altKey: true }), 'browser', true)).toEqual({
      action: 'previous',
    });
  });

  it('takes ⌘S, ⌘L, ⌘E, ⌘↵, ⌥⌘C and ⌥1–⌥9 in both', () => {
    for (const shell of ['desktop', 'browser'] as const) {
      expect(clientKey(key('KeyS', { metaKey: true }), shell, true)).toEqual({ action: 'save' });
      expect(clientKey(key('KeyL', { metaKey: true }), shell, true)).toEqual({ action: 'url' });
      expect(clientKey(key('KeyE', { metaKey: true }), shell, true)).toEqual({ action: 'env' });
      expect(clientKey(key('Enter', { metaKey: true }), shell, true)).toEqual({ action: 'send' });
      const code = key('KeyC', { metaKey: true, altKey: true });
      expect(clientKey(code, shell, true)).toEqual({ action: 'code' });
      expect(clientKey(key('Digit3', { altKey: true }), shell, true)).toEqual({
        action: 'tab',
        tab: 3,
      });
    }
    expect(clientKey(key('Digit0', { altKey: true }), 'browser', true)).toBeUndefined();
  });

  it('reads Ctrl for ⌘ and Alt for ⌥ off Apple platforms', () => {
    const apple = false;
    expect(clientKey(key('KeyS', { ctrlKey: true }), 'browser', apple)).toEqual({
      action: 'save',
    });
    expect(clientKey(key('KeyS', { metaKey: true }), 'browser', apple)).toBeUndefined();
    expect(clientKey(key('KeyT', { ctrlKey: true }), 'desktop', apple)).toEqual({
      action: 'new',
    });
    expect(clientKey(key('Tab', { ctrlKey: true }), 'desktop', apple)).toEqual({ action: 'next' });
  });

  it('wants the exact modifiers: an extra Shift is another chord', () => {
    expect(clientKey(key('KeyS', { metaKey: true, shiftKey: true }), 'browser', true)).toBe(
      undefined,
    );
    expect(clientKey(key('KeyS'), 'browser', true)).toBeUndefined();
  });
});

describe('clientKeyAt (D1728)', () => {
  function pressIn(
    target: HTMLElement,
    init: KeyboardEventInit,
    shell: 'browser' | 'desktop' = 'browser',
  ) {
    let found: ReturnType<typeof clientKeyAt>;
    target.addEventListener('keydown', (event) => (found = clientKeyAt(event, shell, true)), {
      once: true,
    });
    target.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, ...init }));
    return found;
  }

  function editors(): HTMLElement[] {
    const field = document.createElement('input');
    const area = document.createElement('textarea');
    const editable = document.createElement('div');
    editable.setAttribute('contenteditable', 'true');
    const host = document.createElement('div');
    const code = host.attachShadow({ mode: 'open' }).appendChild(document.createElement('div'));
    code.setAttribute('contenteditable', 'true');
    document.body.append(field, area, editable, host);
    return [field, area, editable, code];
  }

  it('leaves the ⌥-only chords to a text field, a text area and the code editor', () => {
    const targets = editors();
    const altOnly = [
      { code: 'KeyT' },
      { code: 'KeyW' },
      { code: 'KeyT', shiftKey: true },
      { code: 'BracketLeft' },
      { code: 'BracketRight' },
      { code: 'Digit5' },
      { code: 'Digit9' },
    ];
    for (const target of targets)
      for (const init of altOnly)
        expect(pressIn(target, { ...init, altKey: true }), `${target.tagName} ${init.code}`).toBe(
          undefined,
        );
    document.body.replaceChildren();
  });

  it('keeps the ⌘ and ⌃ chords in a text field, and the ⌥ ones outside it', () => {
    const [field] = editors();
    if (!field) throw new Error('no field');
    expect(pressIn(field, { code: 'KeyS', metaKey: true })).toEqual({ action: 'save' });
    expect(pressIn(field, { code: 'Enter', metaKey: true })).toEqual({ action: 'send' });
    expect(pressIn(field, { code: 'KeyC', metaKey: true, altKey: true })).toEqual({
      action: 'code',
    });
    expect(pressIn(field, { code: 'KeyW', metaKey: true }, 'desktop')).toEqual({
      action: 'close',
    });
    expect(pressIn(field, { code: 'Tab', ctrlKey: true }, 'desktop')).toEqual({ action: 'next' });
    const button = document.body.appendChild(document.createElement('button'));
    expect(pressIn(button, { code: 'KeyW', altKey: true })).toEqual({ action: 'close' });
    expect(pressIn(button, { code: 'Digit5', altKey: true })).toEqual({ action: 'tab', tab: 5 });
    expect(pressIn(document.body, { code: 'BracketRight', altKey: true })).toEqual({
      action: 'next',
    });
    document.body.replaceChildren();
  });
});

describe('clientKeyAt off Apple platforms', () => {
  function pressIn(target: HTMLElement, init: KeyboardEventInit) {
    let found: ReturnType<typeof clientKeyAt>;
    target.addEventListener('keydown', (event) => (found = clientKeyAt(event, 'browser', false)), {
      once: true,
    });
    target.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, ...init }));
    return found;
  }

  it('leaves Ctrl+Alt chords, which AltGr sends, to a text field and keeps them outside it', () => {
    const field = document.body.appendChild(document.createElement('input'));
    const altGr = { code: 'KeyC', ctrlKey: true, altKey: true };
    expect(pressIn(field, altGr)).toBeUndefined();
    expect(pressIn(field, { code: 'KeyS', ctrlKey: true })).toEqual({ action: 'save' });
    expect(pressIn(field, { code: 'KeyW', altKey: true })).toBeUndefined();
    const button = document.body.appendChild(document.createElement('button'));
    expect(pressIn(button, altGr)).toEqual({ action: 'code' });
    document.body.replaceChildren();
  });
});

describe('chordHint', () => {
  it('writes the chord in force, in Apple marks or words', () => {
    expect(chordHint('new', 'browser', true)).toBe('⌥T');
    expect(chordHint('new', 'desktop', true)).toBe('⌘T');
    expect(chordHint('reopen', 'browser', true)).toBe('⇧⌥T');
    expect(chordHint('code', 'browser', true)).toBe('⌥⌘C');
    expect(chordHint('next', 'desktop', true)).toBe('⌃Tab');
    expect(chordHint('send', 'browser', true)).toBe('⌘↵');
    expect(chordHint('reopen', 'browser', false)).toBe('Alt+Shift+T');
    expect(chordHint('save', 'browser', false)).toBe('Ctrl+S');
    expect(chordHint('next', 'browser', false)).toBe('Alt+]');
  });
});
