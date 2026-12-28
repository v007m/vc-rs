<script lang="ts">
  import EmptyState from '#lib/ui/EmptyState.svelte';
  import Tabs from '#lib/ui/Tabs.svelte';
  import type { AuthTest } from '#lib/settings/authTest.svelte.ts';
  import AuthPane from './AuthPane.svelte';
  import ChecksEditor from './ChecksEditor.svelte';
  import type { ClientSecrets } from './newAuth.svelte.ts';
  import RequestForm from './RequestForm.svelte';
  import type { ClientSession } from './session.svelte.ts';
  import VarsPanel from './VarsPanel.svelte';

  /**
   * The request card of an api tab (D1692, D1695): Params, Headers with the inherited ones
   * read-only, Body, Auth (the api's own, D1698), Vars once the api declares or is given one,
   * and Checks (D1694). Send and keep moved to the Send menu. The method and path sit in the
   * request bar above.
   */
  let {
    client,
    auth,
    profile,
    secrets,
  }: {
    client: ClientSession;
    auth?: AuthTest | undefined;
    profile?: string | undefined;
    /** Where Lock and New auth… keep secrets (D1726). */
    secrets?: ClientSecrets | undefined;
  } = $props();

  let tab = $state('params');
  const request = $derived(client.request);
  // In a project the lock's names are declared when the api tab saves (D1861).
  const lock = $derived(
    secrets && request && secrets.sink.holds === 'names'
      ? request.deferred(secrets.sink)
      : secrets?.sink,
  );
  const tabs = $derived([
    { id: 'params', label: 'Params', ...count(request?.form.query.length) },
    { id: 'headers', label: 'Headers', ...count(request?.form.headers.length) },
    { id: 'body', label: 'Body' },
    { id: 'auth', label: 'Auth' },
    ...(client.vars.length ? [{ id: 'vars', label: 'Vars', ...count(client.vars.length) }] : []),
    { id: 'checks', label: 'Checks', ...count(request?.checks.length) },
  ]);

  function count(n: number | undefined): { count?: string } {
    return n ? { count: String(n) } : {};
  }
</script>

<section class="st-card st-card--glass" aria-labelledby="request-title">
  {#if client.current}
    <div class="card-head">
      <span class="method" data-m={request?.form.method}>{request?.form.method}</span>
      <h2 class="card-title" id="request-title">{client.current.name}</h2>
      <span class="file-ref vc-grow">{client.current.id}</span>
    </div>
    {#if request?.error || client.error}
      <p class="error" role="alert">{request?.error ?? client.error}</p>
    {/if}
    {#if request?.state === 'conflict'}
      <div class="vc-banner" role="alert">
        <span class="vc-grow"
          >Not sent or saved: <code>{request.written?.path}</code> changed on disk since it was read.</span
        >
        <button type="button" class="st-btn st-btn--sm" onclick={() => void request.load()}
          >Reload from disk</button
        >
      </div>
    {/if}
    {#if request && request.notices.length > 0}
      <ul class="notices" aria-label="Not saved">
        {#each request.notices as notice (notice)}<li>{notice}</li>{/each}
      </ul>
    {/if}
    <Tabs
      label="Request"
      {tabs}
      bind:selected={() => (tabs.some((t) => t.id === tab) ? tab : 'params'), (id) => (tab = id)}
    >
      {#snippet panel(id)}
        {#if !request?.written}
          <p class="st-secondary">{request?.state === 'loading' ? 'Reading the api…' : ''}</p>
        {:else if id === 'params' || id === 'headers' || id === 'body'}
          <RequestForm {request} part={id} {lock} />
        {:else if id === 'auth'}
          <AuthPane
            bind:value={request.form.auth}
            {auth}
            {profile}
            explained={request.explained?.auth}
            {secrets}
          />
        {:else if id === 'vars'}
          <VarsPanel {client} />
        {:else}
          <ChecksEditor {request} />
        {/if}
      {/snippet}
    </Tabs>
  {:else}
    <h2 class="vc-sr" id="request-title">Request</h2>
    <div class="resp-empty vc-grow">
      <EmptyState
        icon="flow"
        title="No api picked"
        caption="Pick an api to call it with the project's auth and active profile."
      />
    </div>
  {/if}
</section>

<style>
  .vc-banner {
    margin: 0 var(--st-card-padding) var(--st-space-12);
  }
  .error {
    margin: 0 var(--st-card-padding) var(--st-space-12);
    color: var(--vc-fail-ink);
  }
  .notices {
    margin: 0 var(--st-card-padding) var(--st-space-12);
    padding-left: 18px;
    color: var(--st-text-secondary);
  }
</style>
