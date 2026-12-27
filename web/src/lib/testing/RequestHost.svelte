<script lang="ts">
  import ClientScreen from '#lib/client/ClientScreen.svelte';
  import { ClientLayout } from '#lib/client/layout.svelte.ts';
  import type { ClientPort } from '#lib/client/port.ts';
  import { noSeams } from '#lib/client/seams.ts';
  import type { ClientSession } from '#lib/client/session.svelte.ts';
  import { Toasts } from '#lib/ui/toasts.svelte.ts';
  import SlotHost from './SlotHost.svelte';

  /** The Client screen on one open api, in a project, for the request card's tests. */
  let {
    client,
    port,
    toasts = new Toasts(() => 0),
  }: { client: ClientSession; port: ClientPort; toasts?: Toasts } = $props();

  const args = $derived({
    client,
    port,
    layout: new ClientLayout(undefined),
    history: noSeams,
    project: { configured: true, load: () => Promise.resolve() },
    setup: {
      init: () => Promise.reject(new Error('unused')),
      demo: () => Promise.reject(new Error('unused')),
    },
    toasts,
  });
</script>

<SlotHost screen={ClientScreen} {args} />
