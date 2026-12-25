<script lang="ts">
  import type { InitChoices, OnboardingPort } from '#lib/onboarding/port.ts';
  import SetupDialog from '#lib/onboarding/SetupDialog.svelte';
  import type { ShellPort } from '#lib/scratchpad/shell.ts';
  import WorkspaceSwitcher from '#lib/scratchpad/WorkspaceSwitcher.svelte';
  import type { ProjectStatus } from '#lib/shell/project.svelte.ts';
  import { getShellSlots } from '#lib/shell/slots.svelte.ts';
  import Dialog from '#lib/ui/Dialog.svelte';
  import { getToasts, type Toasts } from '#lib/ui/toasts.svelte.ts';
  import { bodyFile, download, toProjectView } from './bar.ts';
  import ClientSidebar from './ClientSidebar.svelte';
  import ClientTabStrip from './ClientTabStrip.svelte';
  import HarDialog from './HarDialog.svelte';
  import { HarImport } from './har.svelte.ts';
  import CodePanel from './CodePanel.svelte';
  import { clientKey } from './keys.ts';
  import type { ClientLayout } from './layout.svelte.ts';
  import type { ClientPort } from './port.ts';
  import { harOf, hostOf, suggestedSetup } from './recording.ts';
  import RequestBar from './RequestBar.svelte';
  import RequestPanel from './RequestPanel.svelte';
  import ResponsePanel from './ResponsePanel.svelte';
  import SaveAsTest from './SaveAsTest.svelte';
  import SaveDraftDialog from './SaveDraftDialog.svelte';
  import ScratchPanel from './ScratchPanel.svelte';
  import type { AdhocRequest, HistorySource } from './seams.ts';
  import type { ClientSession, ClientTab } from './session.svelte.ts';
  import { message } from './tab.svelte.ts';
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
  let dialog: 'save' | 'setup' | 'review' | Writes | undefined = $state();
  /** The dirty tab whose close waits for an answer. */
  let closing: ClientTab | undefined = $state();
  let code = $state(false);
  const shell = $derived(workspace?.project.shell ?? 'browser');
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

  /** Closes a tab, asking first when it has unsaved edits (§3.8). */
  function close(id: string): void {
    const tab = client.tabs.find((t) => t.id === id);
    if (tab?.dirty) closing = tab;
    else client.close(id);
  }

  /** ⌘S: an api tab writes its edits at once (D1697); a scratch tab is saved as a request. */
  async function save(): Promise<void> {
    const request = client.request;
    if (!request) {
      if (scratch) writing('api');
      return;
    }
    if (request.problem !== undefined) toasts.show(request.problem, 'error');
    else if (!request.dirty) toasts.show('Nothing to save: this request has no edits.');
    else {
      await request.save();
      if (request.saved) toasts.show(`Saved to ${request.written?.path ?? 'its file'}`);
      else if (request.error) toasts.show(request.error, 'error');
    }
  }

  async function curl(): Promise<string | undefined> {
    if (scratch) {
      const got = await scratch.explain();
      if (got.available) return got.value;
      toasts.show(got.reason, 'error');
      return undefined;
    }
    return (await client.explain()) ? client.request?.explained?.curl : undefined;
  }

  async function copyCurl(): Promise<void> {
    try {
      const text = await curl();
      if (text === undefined) return;
      await navigator.clipboard.writeText(text);
      toasts.show('Copied as cURL, with placeholders for credentials.');
    } catch (error) {
      toasts.show(message(error), 'error');
    }
  }

  async function sendAndDownload(): Promise<void> {
    await client.send();
    const file = bodyFile(scratch ? scratch.output : client.result?.output);
    if (file) download(file);
    else if (!client.error) toasts.show('The response has no body to download.');
  }

  function toProject(): void {
    const api = client.current?.id;
    if (!api || !workspace) return;
    void workspace.port('open-project', toProjectView(api)).then((said) => {
      if (said) toasts.show(said, 'error');
    });
  }

  /** What Save would write for a scratch request: the HAR import's preview of the api file. */
  async function preview(request: AdhocRequest): Promise<string> {
    const source = harOf(request);
    const host = hostOf(request);
    if (!source || !host) return '';
    const { files } = await port.importHar({ source, write: false, hosts: [host] });
    return (files.find((f) => f.path.endsWith('.api.yaml')) ?? files[0])?.after ?? '';
  }

  const picks: Readonly<Record<string, () => unknown>> = {
    save: () => save(),
    as: () => writing('api'),
    test: () => (dialog = 'save'),
    project: toProject,
    review: () => (dialog = 'review'),
    code: () => (code = !code),
    curl: () => copyCurl(),
    download: () => sendAndDownload(),
  };

  function pick(id: string): void {
    void picks[id]?.();
  }

  function onkeydown(event: KeyboardEvent): void {
    const key = dialog || closing ? undefined : clientKey(event, shell);
    if (!key || key.action === 'env') return;
    event.preventDefault();
    if (key.action === 'tab') client.pick(key.tab);
    else if (key.action === 'send') {
      if (!(scratch && scratch.type !== 'http' && scratch.stream.live)) void client.send();
    } else if (key.action === 'url') focusUrl();
    else keyed(key.action);
  }

  const keys: Readonly<Record<string, () => unknown>> = {
    new: () => client.scratch(),
    close: () => client.activeId && close(client.activeId),
    reopen: () => client.reopen(),
    next: () => client.step(1),
    previous: () => client.step(-1),
    save: () => save(),
    code: () => (code = !code),
  };

  function keyed(action: string): void {
    void keys[action]?.();
  }

  function focusUrl(): void {
    const field = document.querySelector<HTMLInputElement>('#request-url');
    field?.focus();
    field?.select();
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
  <ClientTabStrip {client} {shell} onclose={close} />
{/snippet}

<svelte:window {onkeydown} />

{#if client.error && !client.current && !dialog}
  <p class="error" role="alert">{client.error}</p>
{/if}
<div class="client">
  <RequestBar
    {client}
    {layout}
    {shell}
    scratchpad={workspace?.project.scratchpad ?? false}
    {code}
    onpick={pick}
  />
  <div class="cards">
    <Split {layout}>
      {#snippet first()}
        {#if scratch}
          <ScratchPanel tab={scratch} />
        {:else}
          <RequestPanel {client} />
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
    {#if code && client.tab}
      <CodePanel {client} {preview} onclose={() => (code = false)} />
    {/if}
  </div>
</div>
<p class="said" role="status">{said}</p>

{#if closing}
  {@const tab = closing}
  <Dialog title="Close {tab.title}?" width={420} onclose={() => (closing = undefined)}>
    <p>Its unsaved edits are lost. Save them first with Save (⌘S), or close it anyway.</p>
    {#snippet actions()}
      <button type="button" class="st-btn" onclick={() => (closing = undefined)}>Cancel</button>
      <button
        type="button"
        class="st-btn st-btn--primary"
        onclick={() => {
          client.close(tab.id);
          closing = undefined;
        }}>Close without saving</button
      >
    {/snippet}
  </Dialog>
{/if}

{#if dialog === 'review' && client.request && client.current}
  <SaveDraftDialog
    request={client.request}
    api={client.current.id}
    onclose={() => (dialog = undefined)}
    onsaved={done}
  >
    {#snippet children(path: string)}
      Method, path, query, headers and body are written back to <code>{path}</code>, keeping its
      comments. Call-level vars and added checks stay in this tab.
    {/snippet}
  </SaveDraftDialog>
{:else if dialog === 'save'}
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
  .cards {
    position: relative;
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 0;
  }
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
