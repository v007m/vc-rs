import { untrack } from 'svelte';

/** Something that counts its changes, such as a pull or the file watch. */
export interface Revisioned {
  readonly revision: number;
}

/**
 * From an effect of the calling component, calls `reload` each time any of `sources` changes,
 * once one has. Every revision is read before any is compared, so the effect follows them all,
 * not only the ones a short-circuit happened to read.
 */
export function reloadOnChange(sources: readonly Revisioned[], reload: () => void): void {
  $effect(() => {
    const revisions = sources.map((source) => source.revision);
    if (revisions.some((revision) => revision > 0)) untrack(reload);
  });
}
