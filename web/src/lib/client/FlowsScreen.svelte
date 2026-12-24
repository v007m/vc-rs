<script lang="ts">
  import { resolve } from '$app/paths';
  import type { RunSession } from '#lib/run/session.svelte.ts';
  import { FlowEditor } from './flow.svelte.ts';
  import FlowPanel from './FlowPanel.svelte';
  import type { ApiInfo, ClientPort, FlowInfo } from './port.ts';
  import { message } from './tab.svelte.ts';

  /**
   * Tests › Flows (D1693): the flow tests, each edited with `FlowPanel` and run as a test. It
   * moved here from the Client, which keeps to requests.
   */
  let {
    port,
    session,
    initial,
  }: {
    port: Pick<ClientPort, 'apis' | 'flows' | 'readDefinition' | 'editFile'>;
    session: Pick<RunSession, 'running' | 'start'>;
    /** The flow test to open first, from `?flow=`. */
    initial?: string | null;
  } = $props();

  let flows: readonly FlowInfo[] = $state([]);
  let apis: readonly ApiInfo[] = $state([]);
  let error = $state('');
  let said = $state('');
  let flow: FlowEditor | undefined = $state();

  async function load(): Promise<void> {
    try {
      [flows, apis] = await Promise.all([port.flows(), port.apis()]);
      error = '';
    } catch (failed) {
      error = message(failed);
    }
  }

  function edit(id: string): void {
    if (flow?.id === id) return;
    flow = new FlowEditor(port, id);
    void flow.load();
  }

  void load().then(() => {
    if (initial && flows.some((listed) => listed.id === initial)) edit(initial);
  });
</script>

<div class="flows-view">
  <section class="st-card st-card--glass" aria-labelledby="flows-title">
    <div class="card-head">
      <h2 class="card-title vc-grow" id="flows-title">Flow tests</h2>
    </div>
    <p class="st-secondary pad">
      A flow is a test whose <code>steps</code> call apis in order, saving values between them.
    </p>
    {#if error}
      <p class="pad error" role="alert">{error}</p>
    {/if}
    <ul class="flows pad" aria-label="Flow tests">
      {#each flows as listed (listed.id)}
        <li>
          <span class="vc-grow"
            ><span class="vc-mono">{listed.id}</span> · {listed.name} · {listed.steps} steps</span
          >
          <button
            type="button"
            class="st-btn st-btn--sm"
            aria-label="Edit {listed.id}"
            aria-pressed={flow?.id === listed.id}
            onclick={() => edit(listed.id)}>Edit</button
          >
          <button
            type="button"
            class="st-btn st-btn--sm"
            aria-label="Run {listed.id}"
            disabled={session.running || (flow?.id === listed.id && flow.dirty)}
            onclick={() => session.start({ selection: { ids: [listed.id] } })}>Run</button
          >
        </li>
      {:else}
        <li class="st-secondary">
          No flow tests yet. In the Client, import a HAR with a flow test to record one.
        </li>
      {/each}
    </ul>
    {#if session.running}
      <a class="pad" href={resolve('/runs')}>See the running flow in Runs</a>
    {/if}
  </section>
  {#if flow}
    <div class="st-card st-card--glass flow-card">
      <FlowPanel
        {flow}
        {apis}
        onsaved={(what) => {
          said = what;
          void load();
        }}
      />
    </div>
  {/if}
  <p class="said" role="status">{said}</p>
</div>

<style>
  .flows-view {
    display: grid;
    align-content: start;
    gap: var(--st-space-16);
    min-width: 0;
    overflow: auto;
  }
  .flow-card {
    padding: var(--st-card-padding);
  }
  .pad {
    margin: 0;
    padding: 0 var(--st-card-padding) var(--st-space-12);
  }
  .error {
    color: var(--vc-fail-ink);
  }
  .flows {
    display: grid;
    gap: var(--st-space-8);
    list-style: none;
  }
  .flows li {
    display: flex;
    align-items: center;
    gap: var(--st-space-8);
  }
  .said {
    margin: 0;
    color: var(--st-text-secondary);
  }
  .said:empty {
    display: none;
  }
</style>
