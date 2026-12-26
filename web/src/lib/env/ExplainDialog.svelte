<script lang="ts">
  import type { ConfigValue } from '#lib/settings/port.ts';
  import Dialog from '#lib/ui/Dialog.svelte';

  /**
   * Explain merged config (D1699): every setting and var under the active profiles, its value
   * (secrets masked by the engine) and the layer that set it, as `vc config explain` gives them.
   */
  let {
    label,
    values,
    onclose,
  }: { label: string; values: readonly ConfigValue[]; onclose: () => void } = $props();
</script>

<Dialog title="Merged config · {label}" {onclose} width={720}>
  <table class="vc-table">
    <caption class="vc-sr">Every setting and var under {label}</caption>
    <thead>
      <tr><th scope="col">Key</th><th scope="col">Value</th><th scope="col">Set by</th></tr>
    </thead>
    <tbody>
      {#each values as { key, layers } (key)}
        {@const winner = layers[0]}
        <tr>
          <th scope="row" class="vc-mono">{key}</th>
          <td class="vc-mono">{winner?.value ?? ''}</td>
          <td>{winner?.source ?? '—'}</td>
        </tr>
      {:else}
        <tr><td colspan="3" class="empty">Nothing to show.</td></tr>
      {/each}
    </tbody>
  </table>
</Dialog>

<style>
  .vc-table th,
  .vc-table td {
    vertical-align: top;
    overflow-wrap: anywhere;
  }
  .empty {
    color: var(--st-text-secondary);
  }
</style>
