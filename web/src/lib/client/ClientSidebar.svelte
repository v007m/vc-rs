<script lang="ts">
  import Icon from '#lib/shell/Icon.svelte';
  import SidebarSection from '#lib/shell/SidebarSection.svelte';
  import { getShellState } from '#lib/shell/state.svelte.ts';
  import GroupTree from '#lib/tree/GroupTree.svelte';
  import Menu from '#lib/ui/Menu.svelte';
  import type { Snippet } from 'svelte';
  import { apiGroups } from './apis.ts';
  import HistoryList from './HistoryList.svelte';
  import type { HistorySource } from './seams.ts';
  import type { ClientSession } from './session.svelte.ts';

  /**
   * The Client's own sidebar (D1692): the workspace switcher, the saved requests as
   * collections, and the history. Each section folds, and the shell remembers which are shut.
   * Flow tests live in Tests › Flows (D1693).
   */
  let {
    client,
    history,
    onadd,
    project = false,
    switcher,
  }: {
    client: ClientSession;
    history: HistorySource;
    /** Carries out a ⊕ item other than New request: `collection`, `har` or `scratchpad`. */
    onadd: (id: string) => void;
    /** In a project (not the Scratch Pad), the ⊕ menu can import from the Scratch Pad. */
    project?: boolean;
    /** The workspace switcher, when the page knows the project. */
    switcher?: Snippet | undefined;
  } = $props();

  const shell = getShellState();
  let filter = $state('');
  const groups = $derived(apiGroups(client.apis, filter));

  function open(id: string): void {
    void client.open(id);
  }

  const adds = $derived([
    { id: 'request', label: 'New request' },
    { id: 'collection', label: 'New collection…' },
    { id: 'har', label: 'Import HAR…' },
    ...(project ? [{ id: 'scratchpad', label: 'Import from the Scratch Pad…' }] : []),
  ]);

  function add(id: string): void {
    if (id === 'request') client.scratch();
    else onadd(id);
  }
</script>

{@render switcher?.()}
<div class="sb-tools">
  <input
    class="st-input sb-filter"
    type="search"
    autocomplete="off"
    aria-label="Filter requests"
    placeholder="Filter requests"
    bind:value={filter}
  />
  <Menu label="New request, collection or import" items={adds} button="st-icon-btn" onpick={add}
    ><Icon name="plus" small /></Menu
  >
</div>
<SidebarSection
  {shell}
  space="client"
  section={{ id: 'collections', label: 'Collections' }}
  meta={String(client.apis.length)}
>
  <GroupTree label="Collections" {groups} current={client.current?.id} onopen={open} />
  {#if groups.length === 0}
    <p class="sb-quiet">
      {client.apis.length
        ? `No request matches “${filter}”.`
        : 'No saved requests yet. Save a request with ⌘S to keep it here.'}
    </p>
  {/if}
</SidebarSection>

<SidebarSection {shell} space="client" section={{ id: 'history', label: 'History' }}>
  <HistoryList source={history} stamp={client.sent} onreopen={(entry) => client.scratch(entry)} />
</SidebarSection>

<style>
  .sb-tools {
    display: flex;
    align-items: center;
    gap: var(--st-space-4);
    margin: 0 var(--st-space-8) var(--st-space-8);
  }
  .sb-filter {
    flex: 1;
    min-width: 0;
  }
  .sb-quiet {
    margin: 0;
    padding: var(--st-space-4) var(--st-space-12);
    color: var(--st-text-secondary);
    font-size: var(--vc-size-caption);
  }
</style>
