<script lang="ts">
  import Dialog from '#lib/ui/Dialog.svelte';
  import { lifetimeLine, type ScratchSecrets } from './scratchSecrets.svelte.ts';
  import SecretValueDialog from './SecretValueDialog.svelte';

  /**
   * The Scratch Pad's secrets on Your settings (D1704, D1723): every name with whether the OS
   * keychain holds its value, never the value. Replace and New ask for a value in a password
   * field; Delete and Remove all go through RemoveSecrets.
   */
  let { secrets }: { secrets: ScratchSecrets } = $props();

  /** The value dialog: a name to replace, or `new`. */
  let asking: { name?: string } | undefined = $state();
  let confirming = $state(false);
  let busy = $derived(secrets.state !== 'idle');
</script>

<section class="secrets" aria-labelledby="scratch-secrets-h">
  <h2 id="scratch-secrets-h" class="st-title3">Scratch Pad secrets</h2>
  <p class="intro">
    Kept in your OS keychain under <code>io.github.v007m.vibranium.scratchpad</code>, by name. A
    request reads one as <code>{'${secret.NAME}'}</code>; no screen shows its value.
  </p>
  {#if secrets.lifetime}<p class="lifetime" role="note">{lifetimeLine(secrets.lifetime)}</p>{/if}
  {#if secrets.error}<p class="error" role="alert">{secrets.error}</p>{/if}
  <table class="vc-table" aria-busy={busy}>
    <caption class="vc-sr">Scratch Pad secrets</caption>
    <thead>
      <tr>
        <th scope="col">Name</th><th scope="col">Value</th>
        <th scope="col"><span class="vc-sr">Actions</span></th>
      </tr>
    </thead>
    <tbody>
      {#each secrets.entries as entry (entry.name)}
        <tr>
          <th scope="row" class="vc-mono">{entry.name}</th>
          <td class={entry.stored ? 'stored' : 'missing'}>{entry.stored ? 'stored' : 'missing'}</td>
          <td class="act">
            <button
              type="button"
              class="st-btn st-btn--ghost st-btn--sm"
              aria-label="Replace {entry.name}"
              disabled={busy}
              onclick={() => (asking = { name: entry.name })}>Replace…</button
            >
            <button
              type="button"
              class="st-btn st-btn--ghost st-btn--sm vc-btn--row-danger"
              aria-label="Delete {entry.name}"
              disabled={busy}
              onclick={() => void secrets.remove([entry.name])}>Delete</button
            >
          </td>
        </tr>
      {:else}
        <tr>
          <td colspan="3" class="empty"
            >{secrets.state === 'loading' ? 'Loading…' : 'No Scratch Pad secrets yet.'}</td
          >
        </tr>
      {/each}
    </tbody>
  </table>
  <div class="actions">
    <p class="status" role="status">{secrets.notice ?? ''}</p>
    <button
      type="button"
      class="st-btn"
      disabled={busy || secrets.entries.length === 0}
      onclick={() => (confirming = true)}>Remove all Scratch Pad secrets…</button
    >
    <button
      type="button"
      class="st-btn st-btn--primary"
      disabled={busy}
      onclick={() => (asking = {})}>New secret…</button
    >
  </div>
</section>

{#if asking}
  <SecretValueDialog
    name={asking.name}
    onstore={(name, value) => secrets.store(name, value)}
    onclose={() => (asking = undefined)}
  />
{/if}
{#if confirming}
  <Dialog title="Remove all Scratch Pad secrets?" width={480} onclose={() => (confirming = false)}>
    <p class="intro">
      Deletes every value from the keychain. Names a saved request uses stay declared, with no
      value.
    </p>
    {#snippet actions()}
      <button type="button" class="st-btn" onclick={() => (confirming = false)}>Cancel</button>
      <button
        type="button"
        class="st-btn st-btn--danger"
        onclick={() => {
          confirming = false;
          void secrets.removeAll();
        }}>Remove all</button
      >
    {/snippet}
  </Dialog>
{/if}

<style>
  .secrets {
    display: grid;
    gap: 12px;
  }
  .intro,
  .lifetime,
  .empty,
  .status {
    margin: 0;
    color: var(--st-text-secondary);
  }
  .act {
    width: 1%;
    white-space: nowrap;
  }
  .stored {
    color: var(--vc-pass);
  }
  .missing {
    color: var(--vc-fail);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    justify-content: flex-end;
  }
  .actions .status {
    flex: 1 1 200px;
  }
  .error {
    margin: 0;
    color: var(--vc-fail);
  }
</style>
