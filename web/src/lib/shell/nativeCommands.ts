import type { PaletteItem } from './palette.ts';

/** The event the desktop shell dispatches on `window` for a menu or tray item (D1597). */
export const nativeCommandEvent = 'vc:command';

/** The ID that opens the command palette, which has no palette item of its own. */
export const paletteCommand = 'shell:palette';

/** What a native command can do: open a screen, or open the palette. */
export type NativeTargets = Readonly<{
  navigate: (href: string) => void;
  openPalette: () => void;
}>;

/**
 * Runs the palette item whose ID the desktop shell sent: its action, or its screen. Anything
 * else (an unknown ID, or a detail that is not a string) does nothing. Whether it ran.
 */
export function runNativeCommand(
  id: unknown,
  items: readonly PaletteItem[],
  targets: NativeTargets,
): boolean {
  if (typeof id !== 'string') return false;
  if (id === paletteCommand) {
    targets.openPalette();
    return true;
  }
  const item = items.find((candidate) => candidate.id === id);
  if (item?.run) item.run();
  else if (item?.href) targets.navigate(item.href);
  return item !== undefined;
}

/** Calls `run` with the detail of each `vc:command` event on `target`; the remover. */
export function listenNativeCommands(target: EventTarget, run: (id: unknown) => void): () => void {
  const listener = (event: Event): void =>
    run(event instanceof CustomEvent ? event.detail : undefined);
  target.addEventListener(nativeCommandEvent, listener);
  return () => target.removeEventListener(nativeCommandEvent, listener);
}
