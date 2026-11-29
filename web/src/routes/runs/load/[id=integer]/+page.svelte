<script lang="ts">
  import type { PageProps } from './$types';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { getRunsSpace } from '#lib/history/space.svelte.ts';
  import LoadScreen from '#lib/load/LoadScreen.svelte';
  import Screen from '#lib/Screen.svelte';
  import { untrack } from 'svelte';

  /** A stored load run, `/runs/load/12` (D639); the top row names it. */
  let { params }: PageProps = $props();
  const space = getRunsSpace();
  const load = space.ports.load;
  const id = $derived(params.id);

  // Only a new `id` opens a run: opening sets `load.run`, which must not open it again.
  $effect(() => {
    const shown = id;
    untrack(() => void load.open(shown));
    space.title = `Load run #${shown}`;
    return () => (space.title = undefined);
  });

  // A run started here (Run again) is not this stored run: show it where the running one lives.
  $effect(() => {
    if (load.running) void goto(resolve('/runs/load'));
  });
</script>

<Screen title="Load run #{id}">
  <LoadScreen session={load} />
</Screen>
