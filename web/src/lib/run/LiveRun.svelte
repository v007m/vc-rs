<script lang="ts">
  import { goto } from '$app/navigation';
  import { runHref } from '#lib/history/links.ts';
  import { testDetail } from '#lib/history/port.ts';
  import RunDetail from '#lib/history/RunDetail.svelte';
  import type { TestHistoryPort } from '#lib/history/seams.ts';
  import SummaryTable from '#lib/results/SummaryTable.svelte';
  import TagRollup from '#lib/results/TagRollup.svelte';
  import EmptyState from '#lib/ui/EmptyState.svelte';
  import RunPanel from './RunPanel.svelte';
  import type { RunSession } from './session.svelte.ts';

  /**
   * The live run (ui.md §6): its head with Stop, Stop now and Skip cleanups, its progress, plan
   * and events, each summarised test's summary as its table (D1341), the run's rollup by tag once
   * it ends (D1452), and each finished test in
   * the same view a stored run has (D634).
   */
  let {
    session,
    history,
    onrun,
  }: { session: RunSession; history: TestHistoryPort; onrun: () => void } = $props();

  const uid = $props.id();
  const tests = $derived(
    session.view.finished.map((test, at) => ({
      ...testDetail(test),
      conversations: session.view.talks[at] ?? [],
    })),
  );
</script>

{#if session.view.phase === 'idle'}
  <EmptyState icon="runs" title="No run is going" caption="Start one here, or with Run in Tests.">
    {#snippet action()}
      <button type="button" class="st-btn st-btn--primary" onclick={onrun}>Run…</button>
    {/snippet}
  </EmptyState>
{:else}
  <div class="live">
    <RunPanel {session} onopen={(id) => void goto(runHref({ id, kind: 'run' }))} />
    {#if session.view.summaries.length}
      <section class="summaries" aria-labelledby="{uid}-sums">
        <h2 class="st-title3" id="{uid}-sums">Summaries</h2>
        {#each session.view.summaries as summary (summary.test)}<SummaryTable {summary} />{/each}
      </section>
    {/if}
    {#if session.view.byTag.length}
      <section class="summaries" aria-labelledby="{uid}-tags">
        <h2 class="st-title3" id="{uid}-tags">By tag</h2>
        <TagRollup rollups={session.view.byTag} />
      </section>
    {/if}
    <RunDetail label="Finished tests" {tests} {history} />
  </div>
{/if}

<style>
  .live {
    display: grid;
    gap: 16px;
  }
  .summaries {
    display: grid;
    gap: 16px;
    padding: 0 20px;
  }
  .summaries h2 {
    margin: 0;
  }
</style>
