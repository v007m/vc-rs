<script lang="ts">
  import { MASKED } from '#lib/settings/port.ts';
  import Icon from '#lib/shell/Icon.svelte';
  import type { ShellKind } from '#lib/shell/project.svelte.ts';
  import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
  import { METHODS } from './apiForm.ts';
  import { chordHint } from './keys.ts';
  import type { ClientLayout } from './layout.svelte.ts';
  import LayoutMenu from './LayoutMenu.svelte';
  import { savable } from './recording.ts';
  import type { CallType } from './seams.ts';
  import type { ClientSession } from './session.svelte.ts';
  import UrlField from './UrlField.svelte';

  /**
   * The request bar (§3.4, D1692, D1696): one select for the method or type, the URL, Send ▾
   * (Send and keep, Send and download response, Copy as cURL), Save ▾ (Save as…, Save as
   * test…, Save to project…, Review changes…) and `</>`. A stream connects in place of a send.
   * Everything but sending is handed to `onpick`, which the screen carries out.
   */
  let {
    client,
    layout,
    shell = 'browser',
    scratchpad = false,
    code = false,
    onpick,
  }: {
    client: ClientSession;
    layout?: ClientLayout;
    shell?: ShellKind;
    /** In the Scratch Pad, Save ▾ offers Save to project… (D1690). */
    scratchpad?: boolean;
    /** Whether the code panel is open. */
    code?: boolean;
    onpick: (id: string) => void;
  } = $props();

  const tab = $derived(client.tab);
  const scratch = $derived(tab?.kind === 'scratch' ? tab : undefined);
  const stream = $derived(scratch && scratch.type !== 'http' ? scratch.stream : undefined);
  const streams: readonly { id: CallType; label: string }[] = [
    { id: 'sse', label: 'SSE' },
    { id: 'websocket', label: 'WebSocket' },
  ];
  const sends: readonly MenuItem[] = $derived([
    { id: 'keep', label: 'Send and keep', meta: 'skips cleanup', disabled: !client.call },
    { id: 'download', label: 'Send and download response' },
    { id: 'curl', label: 'Copy as cURL' },
  ]);
  const saves: readonly MenuItem[] = $derived([
    { id: 'as', label: 'Save as…', disabled: !scratch || !savable(scratch.request) },
    { id: 'test', label: 'Save as test…', disabled: !client.result },
    ...(scratchpad ? [{ id: 'project', label: 'Save to project…', disabled: !client.call }] : []),
    { id: 'review', label: 'Review changes…', disabled: !client.call?.dirty },
  ]);

  async function pickSend(id: string): Promise<void> {
    if (id === 'keep') await client.send(true);
    else onpick(id);
  }

  /** The select's value: the method of an HTTP request, else its type. */
  function kindOf(): string {
    if (!scratch) return client.request?.form.method ?? 'GET';
    if (scratch.type !== 'http') return scratch.type;
    return scratch.bodyMode === 'graphql' ? 'graphql' : scratch.method;
  }

  function setKind(value: string): void {
    const form = client.request?.form;
    if (form) form.method = value;
    if (!scratch) return;
    const method = METHODS.find((m) => m === value);
    if (value === 'graphql') scratch.graphql();
    else if (method) {
      if (scratch.bodyMode === 'graphql') scratch.bodyMode = 'json';
      [scratch.type, scratch.method] = ['http', method];
    } else scratch.type = value as CallType;
  }
</script>

{#if tab}
  <div class="reqbar" role="group" aria-label="Request">
    <label class="vc-sr" for="request-method">Method or type</label>
    <select
      id="request-method"
      class="st-input"
      title="Method or type"
      value={kindOf()}
      disabled={stream?.live}
      onchange={(event) => setKind(event.currentTarget.value)}
    >
      {#each METHODS as method (method)}<option value={method}>{method}</option>{/each}
      {#if scratch}
        <hr />
        <option value="graphql">GraphQL</option>
        {#each streams as type (type.id)}<option value={type.id}>{type.label}</option>{/each}
        <option disabled>gRPC (coming)</option>
        <option disabled>JSON-RPC (coming)</option>
      {/if}
    </select>
    <div class="url" title="URL ({chordHint('url', shell)})">
      {#if scratch}
        <UrlField
          id="request-url"
          label="URL"
          placeholder={'Paste a URL, or type ${baseUrl}/…'}
          bind:value={scratch.url}
        />
      {:else if client.request}
        {@const form = client.request.form}
        <UrlField
          id="request-url"
          label="Path"
          readonly={form.path.includes(MASKED)}
          bind:value={form.path}
        />
      {/if}
    </div>
    {#if stream}
      {#if stream.live}
        <button type="button" class="st-btn" onclick={() => void stream.close()}>Disconnect</button>
      {:else}
        <button
          type="button"
          class="st-btn st-btn--primary"
          disabled={!scratch?.url.trim()}
          onclick={() => void client.send()}>Connect</button
        >
      {/if}
    {:else}
      <div class="btn-split">
        <button
          type="button"
          class="st-btn st-btn--primary"
          title="Send ({chordHint('send', shell)})"
          disabled={client.sending}
          aria-busy={client.sending}
          onclick={() => void client.send()}
          ><Icon name="send" small />{client.sending ? 'Sending…' : 'Send'}</button
        >
        <Menu
          label="More send options"
          items={sends}
          button="st-btn st-btn--primary"
          onpick={(id) => void pickSend(id)}
        >
          <Icon name="chevron" small />
        </Menu>
      </div>
    {/if}
    <div class="btn-split">
      <button
        type="button"
        class="st-btn"
        title="Save ({chordHint('save', shell)})"
        onclick={() => onpick('save')}>Save</button
      >
      <Menu label="More save options" items={saves} button="st-btn" {onpick}>
        <Icon name="chevron" small />
      </Menu>
    </div>
    <button
      type="button"
      class="st-icon-btn"
      aria-label="Code: cURL, vc call, YAML"
      aria-pressed={code}
      title="Code ({chordHint('code', shell)})"
      onclick={() => onpick('code')}><Icon name="code" /></button
    >
    {#if layout}<LayoutMenu {layout} />{/if}
  </div>
{/if}
