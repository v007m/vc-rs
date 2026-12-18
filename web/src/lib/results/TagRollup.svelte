<script lang="ts">
  import { rowLine, type TagRollup } from './tags.ts';

  /** The run's rollup by tag (D1452): a table per namespace, each tag with its title and counts. */
  let { rollups }: { rollups: readonly TagRollup[] } = $props();
  const uid = $props.id();
  const failing = (row: TagRollup['rows'][number]): boolean =>
    row.failed + row.blocked + (row.summariesFailed ?? 0) > 0;
</script>

{#each rollups as rollup, n (rollup.namespace)}
  <section class="namespace" aria-labelledby="{uid}-{n}">
    <h3 id="{uid}-{n}"><code class="vc-mono">{rollup.namespace}</code></h3>
    {#if rollup.rows.length}
      <table>
        <tbody>
          {#each rollup.rows as row (row.tag)}
            <tr data-failed={failing(row)}>
              <th scope="row"><code class="vc-mono">{row.tag}</code></th>
              <td class="title">{row.title ?? ''}</td>
              <td class="counts">{rowLine(row)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="none">No test has a tag in it.</p>
    {/if}
  </section>
{/each}

<style>
  .namespace {
    display: grid;
    gap: 6px;
    min-width: 0;
    overflow-x: auto;
  }
  h3 {
    margin: 0;
    font-size: 14px;
  }
  table {
    border-collapse: collapse;
    font-size: 12.5px;
  }
  th,
  td {
    padding: 3px 12px 3px 0;
    text-align: left;
    font-weight: 400;
    white-space: nowrap;
  }
  /* hairline between tags, never boxes on the card (D658) */
  tr + tr > * {
    border-top: 1px solid var(--st-chrome-separator);
  }
  th {
    color: var(--st-text-primary);
  }
  .title,
  .none {
    color: var(--st-text-secondary);
  }
  .none {
    margin: 0;
    font-size: 12.5px;
  }
  .counts {
    font-variant-numeric: tabular-nums;
  }
  tr[data-failed='true'] .counts {
    color: var(--vc-fail);
  }
</style>
