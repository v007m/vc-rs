<script lang="ts">
  import { page } from '$app/state';
  import { engine } from '#lib/api/transport.ts';
  import FlowsScreen from '#lib/client/FlowsScreen.svelte';
  import { enginePort } from '#lib/client/port.ts';
  import { getRunSession } from '#lib/run/context.ts';
  import Screen from '#lib/Screen.svelte';
</script>

<Screen title="Flows">
  <FlowsScreen
    port={enginePort(engine)}
    session={getRunSession()}
    initial={page.url.searchParams.get('flow')}
  />
</Screen>
