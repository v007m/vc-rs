<script lang="ts">
  import { lifetime, type AuthTest } from '#lib/settings/authTest.svelte.ts';
  import { NewAuth, type ClientSecrets } from './newAuth.svelte.ts';
  import NewAuthDialog from './NewAuthDialog.svelte';
  import type { ApiAuthInfo } from './port.ts';

  /**
   * The request's Auth sub-tab (§3.4, D1698): Inherit (the collection's), None, or an auth
   * definition by name; Test auth fetches the chosen one's credentials without a call and
   * names what they fill in, never their values. The auth's fields show read-only, its secrets
   * by name only. New auth… adds a definition to the config and picks it (D1726, D1844).
   */
  let {
    value = $bindable(),
    auth,
    profile = '',
    explained,
    secrets,
  }: {
    /** `''` inherits, `none` sends none; undefined when the api file sets it with `use`. */
    value: string | undefined;
    /** The project's auth definitions and the test, when the page has them. */
    auth?: AuthTest | undefined;
    profile?: string | undefined;
    /** The auth that applies now, as ExplainApi resolved it (api tabs). */
    explained?: ApiAuthInfo | undefined;
    /** Where New auth… keeps secrets and writes the config; none hides it. */
    secrets?: ClientSecrets | undefined;
  } = $props();

  /** The select's New auth… entry; no auth ID can be it, since IDs are camelCase words. */
  const NEW = '+new';
  let creating: NewAuth | undefined = $state();
  let said = $state('');

  const names = $derived(auth?.auths ?? []);
  const chosen = $derived(value && value !== 'none' ? value : explained?.id);
  const result = $derived(chosen ? auth?.results[chosen] : undefined);

  $effect(() => {
    if (auth && auth.auths.length === 0) void auth.load();
  });

  function picked(select: HTMLSelectElement): void {
    if (select.value !== NEW) {
      value = select.value;
      return;
    }
    select.value = value ?? '';
    if (!secrets) return;
    creating = new NewAuth(secrets);
    void creating.open();
  }

  async function created(id: string, done: string): Promise<void> {
    creating = undefined;
    await auth?.load();
    value = id;
    said = done;
  }

  function list(items: readonly string[]): string {
    return items.length ? items.join(', ') : 'none';
  }
</script>

{#if value === undefined}
  <p class="st-secondary">
    This api sets its auth with <code>use</code> and vars; change it in the api file.
  </p>
{:else}
  <div class="auth-row">
    <label for="request-auth">Auth</label>
    <select
      id="request-auth"
      class="st-input"
      {value}
      onchange={(event) => picked(event.currentTarget)}
    >
      <option value="">Inherit (the collection’s)</option>
      <option value="none">None</option>
      {#each names as name (name)}<option value={name}>{name}</option>{/each}
      {#if value && value !== 'none' && !names.includes(value)}<option {value}>{value}</option>{/if}
      {#if secrets}<option value={NEW}>New auth…</option>{/if}
    </select>
    {#if auth && chosen}
      <button
        type="button"
        class="st-btn st-btn--sm"
        disabled={auth.testing !== undefined}
        onclick={() => void auth.test(chosen, profile)}
        >{auth.testing === chosen ? 'Testing…' : 'Test auth'}</button
      >
    {/if}
  </div>
{/if}
{#if explained}
  <table class="client-table readonly" aria-label="Auth">
    <tbody>
      <tr><th scope="row">Applies</th><td class="vc-mono">{explained.id}</td></tr>
      <tr><th scope="row">Type</th><td class="vc-mono">{explained.type}</td></tr>
      {#if explained.tokenUrl}
        <tr><th scope="row">Token URL</th><td class="vc-mono">{explained.tokenUrl}</td></tr>
      {/if}
      {#if explained.secrets.length}
        <tr><th scope="row">Secrets</th><td class="vc-mono">{list(explained.secrets)}</td></tr>
      {/if}
    </tbody>
  </table>
{:else if value === '' || value === 'none'}
  <p class="st-secondary">
    {value === 'none'
      ? 'No auth is sent with this request.'
      : 'The collection’s auth, or the profile’s, is applied at send time.'}
  </p>
{/if}
<p class="said" role="status">{said}</p>
{#if creating}
  <NewAuthDialog
    auth={creating}
    onclose={() => {
      said = creating?.left ?? '';
      creating = undefined;
    }}
    oncreated={(id, done) => void created(id, done)}
  />
{/if}
{#if auth?.error}
  <p class="error" role="alert">{auth.error}</p>
{:else if result}
  <dl class="result" aria-label="Test auth result">
    {#if result.error}
      <dt>Failed</dt>
      <dd>{result.error}</dd>
    {:else}
      <dt>Issued by</dt>
      <dd class="vc-mono">{result.api}</dd>
      <dt>Headers</dt>
      <dd class="vc-mono">{list(result.headers)}</dd>
      <dt>Query</dt>
      <dd class="vc-mono">{list(result.query)}</dd>
      <dt>Cookies</dt>
      <dd class="vc-mono">{list(result.cookies)}</dd>
      <dt>Lasts</dt>
      <dd>{result.expiresInMs === undefined ? 'not given' : lifetime(result.expiresInMs)}</dd>
    {/if}
  </dl>
{/if}

<style>
  .auth-row {
    display: flex;
    align-items: center;
    gap: var(--st-space-8);
    margin-bottom: var(--st-space-12);
  }
  .auth-row select {
    width: auto;
    min-width: 14em;
  }
  .result {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--st-space-4) var(--st-space-12);
    margin: var(--st-space-12) 0 0;
  }
  .result dt {
    color: var(--st-text-secondary);
  }
  .result dd {
    margin: 0;
  }
  .error {
    color: var(--vc-fail-ink);
  }
  .said {
    margin: 0 0 var(--st-space-12);
    color: var(--st-text-secondary);
  }
  .said:empty {
    display: none;
  }
</style>
