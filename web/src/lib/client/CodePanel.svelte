<script lang="ts">
  import Icon from '#lib/shell/Icon.svelte';
  import Glyph from '#lib/ui/Glyph.svelte';
  import { lens } from '#lib/ui/segmented.ts';
  import { vcCallLine, yamlOf, type CodeKind } from './code.ts';
  import { savable } from './recording.ts';
  import type { AdhocRequest } from './seams.ts';
  import type { ClientSession } from './session.svelte.ts';
  import { message } from './tab.svelte.ts';

  /**
   * The `</>` panel (§3.7, D1700): the open request as cURL, a `vc call` line or the YAML of its
   * api entry. cURL is the engine's, which puts placeholders where credentials go; copying is the
   * only action. A scratch request's YAML is what Save would write, from the HAR import's preview.
   */
  let {
    client,
    preview,
    onclose,
  }: {
    client: ClientSession;
    /** The api file Save would write for a scratch request, or why it cannot. */
    preview: (request: AdhocRequest) => Promise<string>;
    onclose: () => void;
  } = $props();

  type Shown = Readonly<{ text: string; note: string }>;
  const kinds: readonly { id: CodeKind; label: string }[] = [
    { id: 'curl', label: 'cURL' },
    { id: 'call', label: 'vc call' },
    { id: 'yaml', label: 'YAML' },
  ];
  let kind: CodeKind = $state('curl');
  let shown: Shown = $state({ text: '', note: 'Reading…' });
  let copied = $state('');
  let asked = 0;

  $effect(() => {
    const ask = ++asked;
    const tab = client.tab;
    copied = '';
    void read(kind).then((got) => {
      if (ask === asked && tab === client.tab) shown = got;
    });
  });

  async function read(what: CodeKind): Promise<Shown> {
    try {
      return client.call ? await ofApi(what) : await ofScratch(what);
    } catch (error) {
      return { text: '', note: message(error) };
    }
  }

  async function ofApi(what: CodeKind): Promise<Shown> {
    const tab = client.call;
    if (!tab) return { text: '', note: '' };
    if (what === 'call')
      return { text: vcCallLine(tab.api.id, tab.input.vars, tab.keep), note: '' };
    if (what === 'yaml') {
      const written = tab.request.written;
      const edits = tab.dirty ? ' Your unsaved edits are not in it.' : '';
      return {
        text: written ? yamlOf(written.node) : '',
        note: `As saved in ${tab.api.path}.${edits}`,
      };
    }
    const ok = await tab.explain();
    return {
      text: ok ? (tab.request.explained?.curl ?? '') : '',
      note: ok ? '' : (tab.error ?? ''),
    };
  }

  async function ofScratch(what: CodeKind): Promise<Shown> {
    const tab = client.tab?.kind === 'scratch' ? client.tab : undefined;
    if (!tab) return { text: '', note: '' };
    if (what === 'call') {
      return {
        text: '',
        note: 'vc call takes a saved request. Save this one to call it from a terminal.',
      };
    }
    if (what === 'yaml') {
      if (!savable(tab.request))
        return { text: '', note: 'Only a request to a full http(s) URL can be saved.' };
      return { text: await preview(tab.request), note: 'What Save writes.' };
    }
    const got = await tab.explain();
    return got.available ? { text: got.value, note: '' } : { text: '', note: got.reason };
  }

  async function copy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(shown.text);
      copied = 'Copied.';
    } catch {
      copied = 'The browser did not allow copying; select the text instead.';
    }
  }
</script>

<aside class="code-panel st-card st-card--glass" aria-label="Code">
  <div class="code-head">
    <div class="st-segmented" role="group" {@attach lens} aria-label="Code as">
      {#each kinds as k (k.id)}
        <button type="button" aria-pressed={kind === k.id} onclick={() => (kind = k.id)}
          >{k.label}</button
        >
      {/each}
    </div>
    <span class="vc-grow"></span>
    <button
      type="button"
      class="st-icon-btn"
      aria-label="Copy"
      title="Copy"
      disabled={shown.text === ''}
      onclick={() => void copy()}><Glyph name={copied === 'Copied.' ? 'check' : 'copy'} /></button
    >
    <button
      type="button"
      class="st-icon-btn"
      aria-label="Close code"
      title="Close"
      onclick={onclose}><Icon name="x" small /></button
    >
  </div>
  {#if shown.note}<p class="note">{shown.note}</p>{/if}
  {#if shown.text}<pre class="vc-mono" aria-label="Code text">{shown.text}</pre>{/if}
  <p class="note said" role="status">{copied}</p>
</aside>

<style>
  .code-panel {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 3;
    display: flex;
    flex-direction: column;
    width: min(360px, 100%);
    padding: var(--st-space-12);
    gap: var(--st-space-8);
    box-shadow: var(--st-edge-card), var(--st-shadow-lg);
  }
  .code-head {
    display: flex;
    align-items: center;
    gap: var(--st-space-4);
  }
  pre {
    flex: 1 1 auto;
    min-height: 0;
    margin: 0;
    overflow: auto;
    padding: var(--st-space-12);
    border-radius: var(--st-radius-md);
    background: var(--st-surface-wash);
    font-size: var(--vc-size-caption);
    white-space: pre-wrap;
    word-break: break-all;
  }
  .note {
    margin: 0;
    color: var(--st-text-secondary);
    font-size: var(--vc-size-caption);
  }
  .said:empty {
    display: none;
  }
</style>
