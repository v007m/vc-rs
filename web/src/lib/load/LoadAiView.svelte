<script lang="ts">
  import type { LoadReport } from './port.ts';

  /**
   * A finished load run's AI view (D1393, D1394): the whole run's calls to `ai` apis, each model
   * turn one call, and each mix test's score labels with their spread over the iterations. A
   * judge or embedding score is never asked under load, so its label shows only as unknown.
   */
  let { report }: { report: LoadReport } = $props();

  const uid = $props.id();
  const whole = (n: number): string => Math.round(n).toLocaleString('en-US');
  const score = (n: number | undefined): string => (n === undefined ? '—' : n.toFixed(2));
  const percent = (n: number | undefined): string =>
    n === undefined ? '—' : `${+(n * 100).toFixed(1)} %`;
  const ai = $derived(report.ai);
  const calls = $derived.by<readonly (readonly [string, string])[]>(() => {
    if (!ai) return [];
    const rows: [string, string][] = [['Calls', whole(ai.calls)]];
    const { firstToken: first, perTokenP95, outputTokens, outputTokensPerSecond: rate } = ai;
    if (first) {
      rows.push(['First token p50', `${whole(first.p50)} ms`]);
      rows.push(['First token p95', `${whole(first.p95)} ms`]);
      rows.push(['First token p99', `${whole(first.p99)} ms`]);
    }
    if (perTokenP95 !== undefined) rows.push(['Per token p95', `${perTokenP95.toFixed(1)} ms`]);
    if (outputTokens !== undefined) rows.push(['Output tokens', whole(outputTokens)]);
    if (rate !== undefined) rows.push(['Output tokens a second', rate.toFixed(1)]);
    if (ai.cost !== undefined) rows.push(['Cost', `${+ai.cost.toFixed(6)} USD`]);
    return rows;
  });
  const scores = $derived(
    report.tests.flatMap((t) => t.scores.map((s) => ({ test: t.test, ...s }))),
  );
</script>

{#if ai}
  <section class="vc-panel wide" aria-labelledby="{uid}-ai">
    <h3 class="st-title3" id="{uid}-ai">Model calls</h3>
    <dl class="figures">
      {#each calls as [label, value] (label)}
        <div>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      {/each}
    </dl>
  </section>
{/if}
{#if scores.length}
  <section class="vc-panel wide" aria-labelledby="{uid}-scores">
    <h3 class="st-title3" id="{uid}-scores">Scores</h3>
    <table class="vc-table">
      <thead>
        <tr>
          <th scope="col">Test</th><th scope="col">Label</th>
          <th scope="col" class="r">Samples</th><th scope="col" class="r">Mean</th>
          <th scope="col" class="r">p50</th><th scope="col" class="r">p95</th>
          <th scope="col" class="r">p99</th><th scope="col" class="r">Pass</th>
          <th scope="col" class="r">Unknown</th>
        </tr>
      </thead>
      <tbody>
        {#each scores as s (`${s.test} ${s.label}`)}
          <tr>
            <td class="vc-mono">{s.test}</td>
            <td class="vc-mono">{s.label}</td>
            <td class="r">{whole(s.samples)}</td>
            <td class="r">{score(s.mean)}</td>
            <td class="r">{score(s.p50)}</td>
            <td class="r">{score(s.p95)}</td>
            <td class="r">{score(s.p99)}</td>
            <td class="r">{percent(s.passRate)}</td>
            <td class="r">{whole(s.unknown)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="st-secondary">
      A judge or embedding score is not asked in a load run, so it counts as unknown.
    </p>
  </section>
{/if}

<style>
  section {
    display: grid;
    gap: 10px;
    align-content: start;
    overflow-x: auto;
  }
  .wide {
    grid-column: 1 / -1;
  }
  h3,
  p {
    margin: 0;
  }
  .figures {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 10px 16px;
    margin: 0;
  }
  dt {
    font: var(--st-type-caption);
    color: var(--st-text-secondary);
  }
  dd {
    margin: 2px 0 0;
    font-size: var(--vc-size-callout);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .r {
    text-align: right;
  }
</style>
