<script lang="ts">
  import { resolve } from '$app/paths';
  import type { InitChoices, OnboardingPort } from '#lib/onboarding/port.ts';
  import SetupDialog from '#lib/onboarding/SetupDialog.svelte';
  import type { RunSession } from '#lib/run/session.svelte.ts';
  import type { ProjectStatus } from '#lib/shell/project.svelte.ts';
  import { getShellSlots } from '#lib/shell/slots.svelte.ts';
  import { getToasts, type Toasts } from '#lib/ui/toasts.svelte.ts';
  import ClientSidebar from './ClientSidebar.svelte';
  import ClientTabStrip from './ClientTabStrip.svelte';
  import { FlowEditor } from './flow.svelte.ts';
  import FlowPanel from './FlowPanel.svelte';
  import HarDialog from './HarDialog.svelte';
  import { HarImport } from './har.svelte.ts';
  import type { ClientLayout } from './layout.svelte.ts';
  import type { ClientPort } from './port.ts';
  import { harOf, hostOf, suggestedSetup } from './recording.ts';
  import RequestBar from './RequestBar.svelte';
  import RequestPanel from './RequestPanel.svelte';
  import ResponsePanel from './ResponsePanel.svelte';
  import SaveAsTest from './SaveAsTest.svelte';
  import ScratchPanel from './ScratchPanel.svelte';
  import type { HistorySource } from './seams.ts';
  import type { ClientSession } from './session.svelte.ts';
  import Split from './Split.svelte';
  import StreamPanel from './StreamPanel.svelte';

  /**
   * The Client space (ui.md §4): its sidebar and tab strip fill the shell's slots (D537); the
   * stage holds the request bar over the request and response cards, or a flow test's editor.
   * It needs no project: a save that writes files sets one up first (D760).
   */
  let {
    client,
    port,
    session,
    layout,
    history,
    project,
    setup,
    toasts = getToasts(),
  }: {
    client: ClientSession;
    port: Pick<ClientPort, 'importHar' | 'readDefinition' | 'editFile'>;
    session: RunSession;
    layout: ClientLayout;
    history: HistorySource;
    project: Pick<ProjectStatus, 'configured' | 'load'>;
    setup: OnboardingPort;
    toasts?: Toasts;
  } = $props();

  type Writes = 'har' | 'api';
  /** A request to save as an api, recorded when Save as api is picked. */
  type Recorded = Readonly<{ source: string; name: string; host: string }>;
  let mode: 'request' | 'flow' = $state('request');
  let dialog: 'save' | 'setup' | Writes | undefined = $state();
  /** What to open once the project is set up, the request it saves, and the answers it suggests. */
  let pending: { next: Writes; saved?: Recorded; initial: Partial<InitChoices> } | undefined =
    $state();
  let saving = $state('');
  let har: HarImport | undefined = $state();
  let said = $state('');
  let flow: FlowEditor | undefined = $state();
  const tab = $derived(client.tab);
  const scratch = $derived(tab?.kind === 'scratch' ? tab : undefined);

  $effect(() => getShellSlots().fill({ sidebar, top, bare: true }));

  /** The open scratch request as a recording of one exchange, for the HAR import to save. */
  function recorded(): Recorded | undefined {
    const request = scratch?.request;
    const source = request && harOf(request);
    const host = request && hostOf(request);
    if (!scratch || !source || !host) return undefined;
    return { source, host, name: `${scratch.method} ${scratch.url.trim()}` };
  }

  /** Opens `next`, or the project setup first while the folder has none. */
  function writing(next: Writes, saved = next === 'api' ? recorded() : undefined): void {
    if (next === 'api' && !saved) {
      toasts.show('Only a new request to a full http(s) URL can be saved as an api.', 'error');
    } else if (project.configured === false) {
      const initial = saved && scratch ? suggestedSetup(scratch.request) : { sample: false };
      pending = { next, saved, initial };
      dialog = 'setup';
    } else if (saved) {
      saving = saved.name;
      har = new HarImport(port).use(saved.source, saved.name, saved.host);
      dialog = 'api';
    } else {
      har = new HarImport(port);
      dialog = 'har';
    }
  }

  /** Goes on to what the setup was for, once the new project reads back as set up. */
  function setUp(): void {
    const was = pending;
    pending = undefined;
    dialog = undefined;
    if (!was) return;
    if (project.configured) writing(was.next, was.saved);
    else toasts.show('The project was set up but could not be read yet. Try again.', 'error');
  }

  function edit(id: string): void {
    mode = 'flow';
    if (flow?.id === id) return;
    flow = new FlowEditor(port, id);
    void flow.load();
  }

  function done(what: string): void {
    dialog = undefined;
    said = what;
  }
</script>

{#snippet sidebar()}
  <ClientSidebar
    {client}
    {history}
    flow={mode === 'flow' ? flow?.id : undefined}
    onhar={() => writing('har')}
    onapi={() => (mode = 'request')}
    onflow={edit}
  />
{/snippet}

{#snippet top()}
  <ClientTabStrip {client} onpick={() => (mode = 'request')} />
{/snippet}

<h1 class="vc-sr">API client</h1>
{#if client.error && !client.current && !dialog}
  <p class="error" role="alert">{client.error}</p>
{/if}
{#if mode === 'request'}
  <div class="client">
    <RequestBar {client} {layout} onsaveapi={() => writing('api')} />
    <Split {layout}>
      {#snippet first()}
        {#if scratch}
          <ScratchPanel tab={scratch} />
        {:else}
          <RequestPanel {client} onsaved={(what) => (said = what)} />
        {/if}
      {/snippet}
      {#snippet second()}
        {#if scratch && scratch.type !== 'http'}
          <StreamPanel stream={scratch.stream} websocket={scratch.type === 'websocket'} />
        {:else if scratch}
          <ResponsePanel output={scratch.output} sending={scratch.sending} />
        {:else}
          <ResponsePanel
            output={client.result?.output}
            sending={client.sending}
            oncheck={client.request ? (check) => client.request?.addCheck(check) : undefined}
            onsave={client.call ? () => (dialog = 'save') : undefined}
          />
        {/if}
      {/snippet}
    </Split>
  </div>
{:else}
  <div class="flows-view">
    <section class="st-card st-card--glass flows-card" aria-labelledby="flows-title">
      <div class="card-head">
        <h2 class="card-title vc-grow" id="flows-title">Flow tests</h2>
        <button type="button" class="st-btn st-btn--sm" onclick={() => (mode = 'request')}
          >Back to requests</button
        >
      </div>
      <p class="st-secondary pad">
        A flow is a test whose <code>steps</code> call apis in order, saving values between them.
      </p>
      <ul class="flows pad" aria-label="Flow tests">
        {#each client.flows as listed (listed.id)}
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
            No flow tests yet. Import a HAR with a flow test to record one.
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
          apis={client.apis}
          onsaved={(what) => {
            said = what;
            void client.load();
          }}
        />
      </div>
    {/if}
  </div>
{/if}
<p class="said" role="status">{said}</p>

{#if dialog === 'save'}
  <SaveAsTest {client} onclose={() => (dialog = undefined)} onsaved={done} />
{:else if dialog === 'setup' && pending}
  <SetupDialog
    port={setup}
    {project}
    {toasts}
    initial={pending.initial}
    onclose={() => (dialog = pending = undefined)}
    ondone={setUp}
  />
{:else if (dialog === 'har' || dialog === 'api') && har}
  <HarDialog
    {har}
    request={dialog === 'api' ? saving : undefined}
    onclose={() => (dialog = undefined)}
    onwritten={(titles) => {
      done(titles.join(' · ') || 'Imported');
      void client.load();
    }}
  />
{/if}

<style>
  .error {
    margin: 0;
    color: var(--vc-fail-ink);
  }
  .said {
    margin: 0;
    color: var(--st-text-secondary);
  }
  .said:empty {
    display: none;
  }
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
</style>
