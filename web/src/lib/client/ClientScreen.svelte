<script lang="ts">
  import type { InitChoices, OnboardingPort } from '#lib/onboarding/port.ts';
  import SetupDialog from '#lib/onboarding/SetupDialog.svelte';
  import type { ShellPort } from '#lib/scratchpad/shell.ts';
  import type { AuthTest } from '#lib/settings/authTest.svelte.ts';
  import WorkspaceSwitcher from '#lib/scratchpad/WorkspaceSwitcher.svelte';
  import type { ProjectStatus } from '#lib/shell/project.svelte.ts';
  import { getShellSlots } from '#lib/shell/slots.svelte.ts';
  import { getToasts, type Toasts } from '#lib/ui/toasts.svelte.ts';
  import { copyCurl, savePreview, sendAndDownload } from './actions.ts';
  import { toProjectView } from './bar.ts';
  import ClientSidebar from './ClientSidebar.svelte';
  import ClientTabStrip from './ClientTabStrip.svelte';
  import CloseTabDialog from './CloseTabDialog.svelte';
  import HarDialog from './HarDialog.svelte';
  import NewCollectionDialog from './NewCollectionDialog.svelte';
  import { HarImport } from './har.svelte.ts';
  import CodePanel from './CodePanel.svelte';
  import { clientKeyAt } from './keys.ts';
  import type { ClientLayout } from './layout.svelte.ts';
  import type { ClientSecrets } from './newAuth.svelte.ts';
  import type { ClientPort } from './port.ts';
  import { harOf, hostOf, suggestedSetup } from './recording.ts';
  import RequestBar from './RequestBar.svelte';
  import RequestPanel from './RequestPanel.svelte';
  import ResponsePanel from './ResponsePanel.svelte';
  import SaveAsTest from './SaveAsTest.svelte';
  import SaveDraftDialog from './SaveDraftDialog.svelte';
  import ScratchPanel from './ScratchPanel.svelte';
  import type { HistorySource } from './seams.ts';
  import type { ClientSession, ClientTab } from './session.svelte.ts';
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
    auth,
    secrets,
    importing,
    toasts = getToasts(),
  }: {
    client: ClientSession;
    port: Pick<ClientPort, 'importHar' | 'readDefinition' | 'editFile' | 'createCollection'>;
    layout: ClientLayout;
    history: HistorySource;
    project: Pick<ProjectStatus, 'configured' | 'load'>;
    setup: OnboardingPort;
    /** The workspace switcher's project facts and shell, when the page has them. */
    workspace?:
      | {
          project: Pick<ProjectStatus, 'name' | 'scratchpad' | 'shell' | 'recent' | 'profile'>;
          port: ShellPort;
        }
      | undefined;
    /** Where this workspace's open tabs are kept. */
    tabs?: TabStore | undefined;
    /** The auth definitions and Test auth, for the Auth sub-tab. */
    auth?: AuthTest | undefined;
    /** Where the header lock and New auth… keep secrets (D1726). */
    secrets?: ClientSecrets | undefined;
    /** A Scratch Pad collection to import on arrival (`?import=scratchpad&only=`, D1690). */
    importing?: string | undefined;
    toasts?: Toasts;
  } = $props();

  type Writes = 'har' | 'api' | 'collection' | 'scratchpad';
  /** A request to save as an api, recorded when Save as api is picked. */
  type Recorded = Readonly<{ source: string; name: string; host: string }>;
  let dialog: 'save' | 'setup' | 'review' | Writes | undefined = $state();
  /** What the Scratch Pad import copies: a collection's file ID, or `''` for all. */
  let copying = $state('');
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

  let arrived = false;
  $effect(() => {
    if (arrived || importing === undefined || project.configured === undefined) return;
    arrived = true;
    copying = importing;
    writing('scratchpad');
  });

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
    } else if (next === 'scratchpad') {
      har = new HarImport(port).fromScratchpad(copying);
      dialog = 'scratchpad';
    } else {
      har = next === 'har' ? new HarImport(port) : undefined;
      dialog = next;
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

  function toProject(): void {
    const api = client.current?.id;
    if (!api || !workspace) return;
    void workspace.port('open-project', toProjectView(api)).then((said) => {
      if (said) toasts.show(said, 'error');
    });
  }

  const picks: Readonly<Record<string, () => unknown>> = {
    save: () => save(),
    as: () => writing('api'),
    test: () => (dialog = 'save'),
    project: toProject,
    review: () => (dialog = 'review'),
    code: () => (code = !code),
    curl: () => copyCurl(client, toasts),
    download: () => sendAndDownload(client, toasts),
  };

  function pick(id: string): void {
    void picks[id]?.();
  }

  function onkeydown(event: KeyboardEvent): void {
    // A dialog of its own, or one a pane opened (Lock, New auth…), holds the chords (D1851).
    const modal = dialog || closing || document.querySelector('dialog[open]');
    const key = modal ? undefined : clientKeyAt(event, shell);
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
  <ClientSidebar
    {client}
    {history}
    project={workspace ? !workspace.project.scratchpad : false}
    onadd={(id) => {
      copying = '';
      writing(id as Writes);
    }}
  >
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
          <ScratchPanel
            {client}
            tab={scratch}
            {auth}
            {secrets}
            profile={workspace?.project.profile}
          />
        {:else}
          <RequestPanel {client} {auth} {secrets} profile={workspace?.project.profile} />
        {/if}
      {/snippet}
      {#snippet second()}
        {#if scratch && scratch.type !== 'http'}
          <StreamPanel stream={scratch.stream} websocket={scratch.type === 'websocket'} />
        {:else if scratch}
          <ResponsePanel output={scratch.output} sending={scratch.sending} {toasts} />
        {:else}
          <ResponsePanel
            output={client.result?.output}
            sending={client.sending}
            oncheck={client.request ? (check) => client.request?.addCheck(check) : undefined}
            {toasts}
          />
        {/if}
      {/snippet}
    </Split>
    {#if code && client.tab}
      <CodePanel
        {client}
        preview={(request) => savePreview(port, request)}
        onclose={() => (code = false)}
      />
    {/if}
  </div>
</div>
<p class="said" role="status">{said}</p>

{#if closing}
  {@const tab = closing}
  <CloseTabDialog
    title={tab.title}
    onclose={() => (closing = undefined)}
    onconfirm={() => {
      client.close(tab.id);
      closing = undefined;
    }}
  />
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
{:else if dialog === 'collection'}
  <NewCollectionDialog
    {port}
    onclose={() => (dialog = undefined)}
    onmade={(path) => {
      dialog = undefined;
      toasts.show(`Made ${path}`);
      void client.load();
    }}
  />
{:else if (dialog === 'har' || dialog === 'api' || dialog === 'scratchpad') && har}
  <HarDialog
    {har}
    request={dialog === 'api' ? saving : undefined}
    scratchpad={dialog === 'scratchpad' ? copying || 'every collection' : undefined}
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
