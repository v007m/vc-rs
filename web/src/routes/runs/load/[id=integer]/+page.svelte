<script lang="ts">
  import type { PageProps } from './$types';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { getRunsSpace } from '#lib/history/space.svelte.ts';
  import LoadScreen from '#lib/load/LoadScreen.svelte';
  import Screen from '#lib/Screen.svelte';
  import { untrack } from 'svelte';

  /**
   * A stored load run, `/runs/load/12` (D639); the top row names it. It has a session of its own,
   * so a run streaming in Load run leaves it be; Run again starts there and goes there (D765).
   */
  let { params }: PageProps = $props();
  const space = getRunsSpace();
  const stored = space.ports.load.viewer();
  const id = $derived(params.id);

  // Only a new `id` opens a run: opening sets `stored.run`, which must not open it again.
  $effect(() => {
    const shown = id;
    untrack(() => void stored.open(shown));
    space.title = `Load run #${shown}`;
    return () => (space.title = undefined);
  });

  function again(file: string): void {
    void space.ports.load.start(file);
    void goto(resolve('/runs/load'));
  }
</script>

<Screen title="Load run #{id}">
  <LoadScreen session={stored} {again} />
</Screen>
