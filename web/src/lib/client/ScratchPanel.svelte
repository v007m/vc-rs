<script lang="ts">
  import type { AuthTest } from '#lib/settings/authTest.svelte.ts';
  import Tabs from '#lib/ui/Tabs.svelte';
  import AuthPane from './AuthPane.svelte';
  import type { ClientSecrets } from './newAuth.svelte.ts';
  import RowsEditor from './RowsEditor.svelte';
  import type { ScratchTab } from './scratch.svelte.ts';
  import ScratchBodyPane from './ScratchBodyPane.svelte';
  import { usedVars } from './scratchBody.ts';
  import type { ClientSession } from './session.svelte.ts';
  import VarsPanel from './VarsPanel.svelte';

  /**
   * The request card of a scratch tab (D539, D1692): a request with no api. Its URL and type
   * sit in the request bar; Params, Headers, Body, Auth, Vars (once it uses one) and Checks
   * here, the same sub-tabs an api tab has. A stream sends no body; a WebSocket sends its
   * messages from the stream card.
   */
  let {
    client,
    tab,
    auth,
    profile,
    secrets,
  }: {
    client: ClientSession;
    tab: ScratchTab;
    auth?: AuthTest | undefined;
    profile?: string | undefined;
    /** Where Lock and New auth… keep secrets (D1726). */
    secrets?: ClientSecrets | undefined;
  } = $props();

  let part = $state('params');
  const used = $derived(
    usedVars([
      tab.url,
      tab.body,
      tab.gqlQuery,
      tab.gqlVariables,
      ...[...tab.query, ...tab.headers, ...tab.form].map((row) => row.value),
    ]),
  );
  const tabs = $derived([
    { id: 'params', label: 'Params', ...count(tab.query.length) },
    { id: 'headers', label: 'Headers', ...count(tab.headers.length) },
    ...(tab.type === 'http' ? [{ id: 'body', label: 'Body' }] : []),
    { id: 'auth', label: 'Auth' },
    ...(used.length || tab.vars.length
      ? [{ id: 'vars', label: 'Vars', ...count(used.length) }]
      : []),
    { id: 'checks', label: 'Checks' },
  ]);

  function count(n: number): { count?: string } {
    return n ? { count: String(n) } : {};
  }
</script>

<section class="st-card st-card--glass" aria-labelledby="scratch-title">
  <div class="card-head">
    <span class="method" data-m={tab.badge}>{tab.badge}</span>
    <h2 class="card-title vc-grow" id="scratch-title">
      <label class="vc-sr" for="scratch-name">Tab name</label>
      <input id="scratch-name" class="title-input" autocomplete="off" bind:value={tab.title} />
    </h2>
  </div>
  {#if tab.unavailable}
    <p class="note" role="status">{tab.unavailable}</p>
  {:else if tab.error}
    <p class="note error" role="alert">{tab.error}</p>
  {/if}
  <Tabs
    label="Request"
    {tabs}
    bind:selected={() => (tabs.some((t) => t.id === part) ? part : 'params'), (id) => (part = id)}
  >
    {#snippet panel(id)}
      {#if id === 'params'}
        <RowsEditor
          rows={tab.query}
          noun="Query parameter"
          empty="No query parameters."
          onadd={() => tab.addRow('query')}
          onremove={(at) => tab.removeRow('query', at)}
        />
      {:else if id === 'headers'}
        <RowsEditor
          rows={tab.headers}
          noun="Header"
          empty="No headers. The profile's headers and auth are added at send time."
          onadd={() => tab.addRow('headers')}
          onremove={(at) => tab.removeRow('headers', at)}
          lock={secrets?.sink.holds === 'values' ? secrets.sink : undefined}
        />
      {:else if id === 'body'}
        <ScratchBodyPane {tab} />
      {:else if id === 'auth'}
        <AuthPane bind:value={tab.auth} {auth} {profile} {secrets} />
      {:else if id === 'vars'}
        {#if used.length}
          <p class="st-secondary">
            This request uses {used.map((name) => `\${var.${name}}`).join(', ')}.
          </p>
        {/if}
        <VarsPanel {client} />
      {:else}
        <p class="st-secondary">
          Save the request to keep checks with it. Until then, the response's status and body show
          what came back.
        </p>
      {/if}
    {/snippet}
  </Tabs>
</section>

<style>
  .title-input {
    width: 100%;
    min-width: 0;
    padding: 0;
    border: 0;
    border-radius: var(--st-radius-xs);
    background: transparent;
    color: inherit;
    font: inherit;
    letter-spacing: inherit;
  }
  .title-input:hover {
    background: var(--st-surface-wash);
  }
  .note {
    margin: 0 var(--st-card-padding) var(--st-space-12);
    color: var(--st-text-secondary);
  }
  .error {
    color: var(--vc-fail-ink);
  }
</style>
