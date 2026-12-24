<script lang="ts">
  import type { InitChoices, OnboardingPort } from '#lib/onboarding/port.ts';
  import SetupDialog from '#lib/onboarding/SetupDialog.svelte';
  import type { ShellPort } from '#lib/scratchpad/shell.ts';
  import WorkspaceSwitcher from '#lib/scratchpad/WorkspaceSwitcher.svelte';
  import type { ProjectStatus } from '#lib/shell/project.svelte.ts';
  import { getShellSlots } from '#lib/shell/slots.svelte.ts';
  import { getToasts, type Toasts } from '#lib/ui/toasts.svelte.ts';
  import ClientSidebar from './ClientSidebar.svelte';
  import ClientTabStrip from './ClientTabStrip.svelte';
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
  import type { TabStore } from './tabs.ts';

  /**
   * The Client space (D1692): its sidebar and tab strip fill the shell's slots (D537); the
   * stage holds the request bar over the request and response cards. It needs no project: a
   * save that writes files sets one up first (D760). Open tabs are kept per workspace (D1691).
   */
  let {
    client,
    port,
    layout,
    history,
    project,
    setup,
    workspace,
    tabs,
    toasts = getToasts(),
  }: {
    client: ClientSession;
    port: Pick<ClientPort, 'importHar' | 'readDefinition' | 'editFile'>;
    layout: ClientLayout;
    history: HistorySource;
    project: Pick<ProjectStatus, 'configured' | 'load'>;
    setup: OnboardingPort;
    /** The workspace switcher's project facts and shell, when the page has them. */
    workspace?:
      | {
          project: Pick<ProjectStatus, 'name' | 'scratchpad' | 'shell' | 'recent'>;
          port: ShellPort;
        }
      | undefined;
    /** Where this workspace's open tabs are kept. */
    tabs?: TabStore | undefined;
    toasts?: Toasts;
  } = $props();

  type Writes = 'har' | 'api';
  /** A request to save as an api, recorded when Save as api is picked. */
  type Recorded = Readonly<{ source: string; name: string; host: string }>;
  let dialog: 'save' | 'setup' | Writes | undefined = $state();
  /** What to open once the project is set up, the request it saves, and the answers it suggests. */
  let pending: { next: Writes; saved?: Recorded; initial: Partial<InitChoices> } | undefined =
    $state();
  let saving = $state('');
  let har: HarImport | undefined = $state();
  let said = $state('');
  const tab = $derived(client.tab);
  const scratch = $derived(tab?.kind === 'scratch' ? tab : undefined);

  $effect(() => getShellSlots().fill({ sidebar, top, bare: true }));

  let restored = $state(false);
  $effect(() => {
    if (restored || !client.loaded || !tabs) return;
    restored = true;
    void client.restore(tabs?.read());
  });
  $effect(() => {
    if (restored) tabs?.write(client.snapshot());
  });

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

  function done(what: string): void {
    dialog = undefined;
    said = what;
  }
</script>

{#snippet sidebar()}
  <ClientSidebar {client} {history} onhar={() => writing('har')}>
    {#snippet switcher()}
      {#if workspace}
        <WorkspaceSwitcher project={workspace.project} port={workspace.port} {toasts} />
      {/if}
    {/snippet}
  </ClientSidebar>
{/snippet}

{#snippet top()}
  <ClientTabStrip {client} />
{/snippet}

{#if client.error && !client.current && !dialog}
  <p class="error" role="alert">{client.error}</p>
{/if}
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
</style>
