/**
 * The page's unsaved edits (D1823). Each screen that holds edits registers a check; the page then
 * asks before it unloads (`beforeunload`, so a browser tab of `vc ui` warns too), and answers the
 * desktop shell, which asks through `window.__vcUnsaved` before it shows another page or stops the
 * server. Once the shell's own dialog has discarded the edits (`window.__vcDiscard`), the unload
 * does not ask again.
 */

/** The window, with the two calls the desktop shell makes. */
type ShellWindow = Window & { __vcUnsaved?: () => boolean; __vcDiscard?: () => void };

const checks = new Set<() => boolean>();

/** Whether any screen holds unsaved edits. */
export function hasUnsaved(): boolean {
  for (const check of checks) if (check()) return true;
  return false;
}

/** Counts `check` among the page's unsaved edits until the returned function is called. */
export function guardUnsaved(check: () => boolean): () => void {
  checks.add(check);
  return () => checks.delete(check);
}

/** Asks before `target` unloads with unsaved edits, and answers the shell; undone by the result. */
export function installUnsavedGuard(target: Window = window): () => void {
  const shell = target as ShellWindow;
  let discarded = false;
  const leaving = (event: BeforeUnloadEvent): void => {
    if (!discarded && hasUnsaved()) event.preventDefault();
  };
  target.addEventListener('beforeunload', leaving);
  shell.__vcUnsaved = hasUnsaved;
  shell.__vcDiscard = () => {
    discarded = true;
  };
  return () => {
    target.removeEventListener('beforeunload', leaving);
    delete shell.__vcUnsaved;
    delete shell.__vcDiscard;
  };
}
