<script lang="ts">
  import Dialog from '#lib/ui/Dialog.svelte';
  import type { ClientPort } from './port.ts';
  import { message } from './tab.svelte.ts';

  /**
   * New collection (§3.2, D1719): an empty api file, `services/<name>/<name>.api.yaml`, made
   * through CreateFile as `vc new file` makes one. Saved requests then go into it.
   */
  let {
    port,
    onclose,
    onmade,
  }: {
    port: Pick<ClientPort, 'createCollection'>;
    onclose: () => void;
    onmade: (path: string) => void;
  } = $props();

  let name = $state('');
  let busy = $state(false);
  let error = $state('');
  const problem = $derived(
    name === '' || /^[a-z][a-z0-9-]*$/.test(name)
      ? ''
      : 'Use lower-case letters, digits and hyphens, starting with a letter.',
  );

  async function make(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (name === '' || problem || busy) return;
    busy = true;
    try {
      onmade(await port.createCollection(name));
    } catch (failed) {
      error = message(failed);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog title="New collection" width={460} {onclose} onsubmit={(event) => void make(event)}>
  <label class="field">
    <span>Name</span>
    <input
      class="st-input vc-mono"
      autocomplete="off"
      spellcheck="false"
      placeholder="github"
      aria-invalid={problem !== ''}
      aria-describedby="collection-help"
      bind:value={name}
    />
  </label>
  <p class="help" id="collection-help">
    {problem || `Makes services/${name || '<name>'}/${name || '<name>'}.api.yaml.`}
  </p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#snippet actions()}
    <button type="button" class="st-btn" onclick={onclose}>Cancel</button>
    <button type="submit" class="st-btn st-btn--primary" disabled={!name || !!problem || busy}
      >Create</button
    >
  {/snippet}
</Dialog>

<style>
  .field {
    display: grid;
    gap: 4px;
    font-weight: 500;
  }
  .help {
    margin: 6px 0 0;
    color: var(--st-text-secondary);
  }
  .error {
    margin: 6px 0 0;
    color: var(--vc-fail-ink);
  }
</style>
