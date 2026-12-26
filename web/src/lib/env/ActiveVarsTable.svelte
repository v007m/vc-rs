<script lang="ts">
  import Icon from '#lib/shell/Icon.svelte';
  import type { EnvVars } from './envVars.svelte.ts';

  /** The active vars, each with its value as the engine masks it and the layer it came from. */
  let { env }: { env?: EnvVars | undefined } = $props();
</script>

<table class="vars" aria-busy={env?.loading ?? false}>
  <thead class="vc-sr">
    <tr><th scope="col">Name</th><th scope="col">Value</th><th scope="col">Layer</th></tr>
  </thead>
  <tbody>
    {#each env?.vars ?? [] as row (row.name)}
      <tr>
        <th scope="row">{row.name}</th>
        <td class="v" title={row.secret ? 'A secret: shown masked' : row.value}>
          {#if row.secret}<Icon name="lock" /><span class="vc-sr"
              >secret, masked:
            </span>{/if}{row.value}
        </td>
        <td class="from">{row.from}</td>
      </tr>
    {:else}
      <tr>
        <td colspan="3" class="quiet">{env?.loading ? 'Loading…' : 'No variables set.'}</td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  .vars {
    width: 100%;
    border-collapse: collapse;
    font: var(--st-type-caption);
  }
  .vars th,
  .vars td {
    height: 26px;
    padding: 0 4px;
    text-align: left;
    font-weight: normal;
  }
  .vars th,
  .vars .v {
    font-family: var(--st-font-mono);
  }
  .vars .v {
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--st-text-secondary);
  }
  .vars .v > :global(.st-icon) {
    width: 10px;
    height: 10px;
    margin-right: 4px;
    vertical-align: -1px;
  }
  .vars .from {
    text-align: right;
    white-space: nowrap;
    color: var(--st-text-secondary);
  }
  .quiet {
    padding: 6px 10px;
    color: var(--st-text-secondary);
  }
</style>
