<script lang="ts">
  import { engine } from '#lib/api/transport.ts';
  import Screen from '#lib/Screen.svelte';
  import { getRunSession } from '#lib/run/context.ts';
  import { enginePort as skipPort } from '#lib/skip/port.ts';
  import { Catalog } from '#lib/tests/catalog.svelte.ts';
  import Explorer from '#lib/tests/Explorer.svelte';
  import { reloadOnChange } from '#lib/shell/reload.svelte.ts';
  import { getFileWatch } from '#lib/shell/watch.svelte.ts';
  import { getVcsSession } from '#lib/vcs/context.ts';

  const session = getRunSession();
  const catalog = new Catalog(engine);
  void catalog.load();
  const vcs = getVcsSession();
  const watch = getFileWatch();
  // A pull, or a save by anything else, changed the files on disk.
  reloadOnChange([vcs, watch], () => void catalog.load());
</script>

<Screen title="Tests">
  <Explorer {catalog} {session} skips={skipPort(engine)} />
</Screen>
