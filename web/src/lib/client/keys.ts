import { isApple, typesText } from '#lib/shell/keys.ts';
import type { ShellKind } from '#lib/shell/project.svelte.ts';

/**
 * The Client's chords (docs/design/projectless-client.md §3.8, D1701). The desktop takes ⌘T,
 * ⌘W, ⇧⌘T and ⌃Tab; a browser, where Chrome keeps those, takes ⌥T, ⌥W, ⇧⌥T and ⌥]/⌥[.
 * ⌘↵, ⌘S, ⌘L, ⌘E, ⌥⌘C and ⌥1–⌥9 work in both. Off Apple platforms Ctrl stands for ⌘ and Alt
 * for ⌥ (D600). Letters are read by `code`, since ⌥T types `†` on a Mac.
 */
export type ClientAction =
  'send' | 'save' | 'url' | 'new' | 'close' | 'reopen' | 'next' | 'previous' | 'env' | 'code';

/** A chord's keys: `mod` is ⌘ (Ctrl off Apple), `ctrl` the literal ⌃ on Apple. */
type Chord = Readonly<{ code: string; mod?: true; alt?: true; shift?: true; ctrl?: true }>;

type Chords = Readonly<Record<ClientAction, Chord>>;

const both = {
  send: { code: 'Enter', mod: true },
  save: { code: 'KeyS', mod: true },
  url: { code: 'KeyL', mod: true },
  env: { code: 'KeyE', mod: true },
  code: { code: 'KeyC', mod: true, alt: true },
} as const;

const chords: Readonly<Record<ShellKind, Chords>> = {
  desktop: {
    ...both,
    new: { code: 'KeyT', mod: true },
    close: { code: 'KeyW', mod: true },
    reopen: { code: 'KeyT', mod: true, shift: true },
    next: { code: 'Tab', ctrl: true },
    previous: { code: 'Tab', ctrl: true, shift: true },
  },
  browser: {
    ...both,
    new: { code: 'KeyT', alt: true },
    close: { code: 'KeyW', alt: true },
    reopen: { code: 'KeyT', alt: true, shift: true },
    next: { code: 'BracketRight', alt: true },
    previous: { code: 'BracketLeft', alt: true },
  },
};

export type ClientKey = Readonly<{ action: ClientAction } | { action: 'tab'; tab: number }>;

export type KeyEventLike = Pick<
  KeyboardEvent,
  'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'
>;

type Held = Readonly<{ meta: boolean; ctrl: boolean; alt: boolean; shift: boolean }>;

function held(chord: Chord, apple: boolean): Held {
  const mod = chord.mod === true;
  const ctrl = chord.ctrl === true;
  const alt = chord.alt === true;
  const shift = chord.shift === true;
  return apple ? { meta: mod, ctrl, alt, shift } : { meta: false, ctrl: mod || ctrl, alt, shift };
}

function pressed(event: KeyEventLike, chord: Chord, apple: boolean): boolean {
  const want = held(chord, apple);
  return (
    event.code === chord.code &&
    event.metaKey === want.meta &&
    event.ctrlKey === want.ctrl &&
    event.altKey === want.alt &&
    event.shiftKey === want.shift
  );
}

/** ⌥1–⌥9 (Alt+1–9 off Apple): the tab at that place, counted from 1. */
function tabKey(event: KeyEventLike): number | undefined {
  if (!event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return undefined;
  const digit = /^Digit([1-9])$/.exec(event.code)?.[1];
  return digit ? Number(digit) : undefined;
}

/** The Client action `event` asks for in `shell`, if any. */
export function clientKey(
  event: KeyEventLike,
  shell: ShellKind,
  apple = isApple(),
): ClientKey | undefined {
  const tab = tabKey(event);
  if (tab !== undefined) return { action: 'tab', tab };
  const set = chords[shell];
  const action = (Object.keys(set) as ClientAction[]).find((a) => pressed(event, set[a], apple));
  return action ? { action } : undefined;
}

/** Whether `event` holds ⌥ (Alt off Apple) with neither ⌘ nor Ctrl. */
function altOnly(event: KeyEventLike): boolean {
  return event.altKey && !event.metaKey && !event.ctrlKey;
}

/** Whether `event` holds Ctrl+Alt with no ⌘: what AltGr sends on Windows (`ć` on Polish). */
function altGraph(event: KeyEventLike): boolean {
  return event.altKey && event.ctrlKey && !event.metaKey;
}

/** Whether a text field keeps `event`: an ⌥-only chord, or off Apple a Ctrl+Alt one (D1781). */
function typed(event: KeyEventLike, apple: boolean): boolean {
  return altOnly(event) || (!apple && altGraph(event));
}

/** A key event with where it was pressed. */
export type KeyEventAt = KeyEventLike & Pick<KeyboardEvent, 'target' | 'composedPath'>;

/**
 * `clientKey`, except that an ⌥-only chord (⌥T, ⌥W, ⇧⌥T, ⌥[, ⌥], ⌥1–⌥9) pressed in a text field,
 * a text area or the code editor is left to it (D1728): on a German or French Mac ⌥5 and ⌥8 type
 * brackets, and on any Mac ⌥W types `∑`. Off Apple platforms Ctrl+Alt (⌥⌘C's Ctrl+Alt+C) is left
 * to it too, since AltGr sends it (D1781). The other ⌘ and ⌃ chords work everywhere. The
 * innermost target counts, so the editor in its shadow root keeps the key.
 */
export function clientKeyAt(
  event: KeyEventAt,
  shell: ShellKind,
  apple = isApple(),
): ClientKey | undefined {
  if (typed(event, apple) && typesText(event.composedPath()[0] ?? event.target)) return undefined;
  return clientKey(event, shell, apple);
}

const names: Readonly<Record<string, readonly [apple: string, other: string]>> = {
  Enter: ['↵', 'Enter'],
  Tab: ['Tab', 'Tab'],
  BracketRight: [']', ']'],
  BracketLeft: ['[', '['],
};

function keyName(code: string, apple: boolean): string {
  const named = names[code];
  if (named) return apple ? named[0] : named[1];
  return code.replace(/^(Key|Digit)/, '');
}

/** The chord for `action` where you are, as text: `⇧⌥T` on Apple (as the design writes them), `Alt+Shift+T` elsewhere. */
export function chordHint(action: ClientAction, shell: ShellKind, apple = isApple()): string {
  const chord = chords[shell][action];
  const want = held(chord, apple);
  const key = keyName(chord.code, apple);
  if (apple) {
    const marks = [want.ctrl && '⌃', want.shift && '⇧', want.alt && '⌥', want.meta && '⌘'];
    return `${marks.filter(Boolean).join('')}${key}`;
  }
  const words = [want.ctrl && 'Ctrl', want.alt && 'Alt', want.shift && 'Shift'];
  return [...words.filter(Boolean), key].join('+');
}
