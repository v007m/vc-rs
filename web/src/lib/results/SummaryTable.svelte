<script lang="ts">
  import { summaryGlyph, summaryWord, type SummaryGrid } from './summary.ts';

  let { summary }: { summary: SummaryGrid } = $props();
  const uid = $props.id();
  const matrix = $derived(summary.columns.some((column) => column !== ''));
  /** A value's gate mark, for its colour: the first of ✓ ✕ ? ! – after the number. */
  function verdict(value: string): string {
    const mark = /\s([✓✕?!–])\s/u.exec(value)?.[1];
    return mark === '✓' ? 'pass' : mark === '✕' ? 'fail' : mark ? 'unknown' : '';
  }
</script>

<section class="summary" data-status={summary.status} aria-labelledby="{uid}-title">
  <h3 id="{uid}-title">
    <span class="mark" aria-hidden="true">{summaryGlyph[summary.status]}</span>
    <code class="vc-mono">{summary.label}</code>
    <span class="word">{summaryWord[summary.status]}</span>
  </h3>
  <p class="head">{summary.head}</p>
  <div class="scroll">
    <table class="vc-mono">
      {#if matrix}
        <thead>
          <tr>
            <th scope="col"><span class="vc-sr">Score</span></th>
            <th scope="col"><span class="vc-sr">Measure</span></th>
            {#each summary.columns as column, i (i)}<th scope="col">{column}</th>{/each}
          </tr>
        </thead>
      {/if}
      <tbody>
        {#each summary.rows as row, r (r)}
          <tr class:first={row.label !== ''}>
            <th scope="row">{row.label}</th>
            <td class="measure">{row.measure}</td>
            {#each row.values as value, c (c)}
              <td data-verdict={verdict(value)}>{value}</td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {#if summary.message}<p class="message vc-mono" role="note">{summary.message}</p>{/if}
</section>

<style>
  .summary {
    display: grid;
    gap: 6px;
    min-width: 0;
  }
  h3 {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px;
    margin: 0;
    font-size: 14px;
  }
  .mark,
  .word {
    color: var(--st-text-secondary);
  }
  [data-status='passed'] .mark {
    color: var(--vc-pass);
  }
  [data-status='failed'] .mark,
  [data-status='failed'] .word {
    color: var(--vc-fail);
  }
  [data-status='allowedFailure'] .mark {
    color: var(--vc-warn);
  }
  .head {
    margin: 0;
    font-size: 12.5px;
    color: var(--st-text-secondary);
  }
  .scroll {
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    font-size: 12.5px;
  }
  th,
  td {
    padding: 3px 12px 3px 0;
    text-align: left;
    white-space: nowrap;
    font-weight: 400;
  }
  thead th {
    color: var(--st-text-secondary);
  }
  /* hairline above each entry, never boxes on the card (D658) */
  tr.first > * {
    border-top: 1px solid var(--st-chrome-separator);
  }
  tbody th {
    color: var(--st-text-primary);
    font-weight: 600;
  }
  .measure {
    color: var(--st-text-secondary);
  }
  td[data-verdict='pass'] {
    color: var(--vc-pass);
  }
  td[data-verdict='fail'] {
    color: var(--vc-fail);
  }
  td[data-verdict='unknown'] {
    color: var(--vc-warn);
  }
  .message {
    margin: 0;
    font-size: 12.5px;
    color: var(--vc-fail);
    overflow-wrap: anywhere;
  }
</style>
