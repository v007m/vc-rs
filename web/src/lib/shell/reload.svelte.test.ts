import { flushSync } from 'svelte';
import { describe, expect, it } from 'vitest';
import { reloadOnChange } from './reload.svelte.ts';

describe('reloadOnChange', () => {
  it('reloads for every change of each source, whichever changed first', () => {
    const pull = $state({ revision: 0 });
    const watch = $state({ revision: 0 });
    let reloads = 0;
    const cleanup = $effect.root(() => reloadOnChange([pull, watch], () => (reloads += 1)));
    flushSync();
    expect(reloads).toBe(0);
    pull.revision += 1;
    flushSync();
    expect(reloads).toBe(1);
    watch.revision += 1;
    flushSync();
    expect(reloads).toBe(2);
    watch.revision += 1;
    flushSync();
    expect(reloads).toBe(3);
    cleanup();
  });
});
