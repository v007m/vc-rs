<script lang="ts">
  import { lens } from '#lib/ui/segmented.ts';
  import RowsEditor from './RowsEditor.svelte';
  import type { ScratchTab } from './scratch.svelte.ts';
  import type { ScratchBodyMode } from './scratchBody.ts';

  /**
   * A scratch request's body (§3.4): None, JSON, Text, Form or GraphQL. Multipart and Binary
   * need a saved request, since an ad hoc body refuses `$file` and `$base64`.
   */
  let { tab }: { tab: ScratchTab } = $props();

  const modes: readonly { id: ScratchBodyMode | 'multipart' | 'binary'; label: string }[] = [
    { id: 'none', label: 'None' },
    { id: 'json', label: 'JSON' },
    { id: 'text', label: 'Text' },
    { id: 'form', label: 'Form' },
    { id: 'multipart', label: 'Multipart' },
    { id: 'binary', label: 'Binary' },
    { id: 'graphql', label: 'GraphQL' },
  ];
  const saved = new Set(['multipart', 'binary']);
</script>

<div class="st-segmented" role="group" {@attach lens} aria-label="Body">
  {#each modes as mode (mode.id)}
    <button
      type="button"
      aria-pressed={tab.bodyMode === mode.id}
      disabled={saved.has(mode.id)}
      title={saved.has(mode.id) ? 'Save the request to send files' : undefined}
      onclick={() => (tab.bodyMode = mode.id as ScratchBodyMode)}>{mode.label}</button
    >
  {/each}
</div>
{#if tab.bodyMode === 'none'}
  <p class="hint">No body is sent. Multipart and Binary need a saved request, to send files.</p>
{:else if tab.bodyMode === 'form'}
  <RowsEditor
    rows={tab.form}
    noun="Form field"
    empty="No form fields."
    onadd={() => tab.addRow('form')}
    onremove={(at) => tab.removeRow('form', at)}
  />
{:else if tab.bodyMode === 'graphql'}
  <label class="label" for="scratch-gql">Query</label>
  <textarea
    id="scratch-gql"
    class="st-input st-input--rect vc-mono"
    rows="7"
    spellcheck="false"
    placeholder={'query { me { id name } }'}
    bind:value={tab.gqlQuery}></textarea>
  <label class="label" for="scratch-gql-vars">Variables (JSON)</label>
  <textarea
    id="scratch-gql-vars"
    class="st-input st-input--rect vc-mono"
    rows="3"
    spellcheck="false"
    placeholder={'{ "id": "${var.userId}" }'}
    bind:value={tab.gqlVariables}></textarea>
{:else}
  <label class="vc-sr" for="scratch-body"
    >{tab.bodyMode === 'json' ? 'JSON body' : 'Text body'}</label
  >
  <textarea
    id="scratch-body"
    class="st-input st-input--rect vc-mono"
    rows="10"
    spellcheck="false"
    placeholder={tab.bodyMode === 'json' ? '{ "name": "${var.userName}" }' : ''}
    bind:value={tab.body}></textarea>
{/if}
{#if tab.bodyProblem}
  <p class="hint error" role="alert">{tab.bodyProblem}</p>
{:else if tab.bodyMode !== 'none'}
  <p class="hint">Templates like <code>${'{var.name}'}</code> resolve at send time.</p>
{/if}

<style>
  textarea {
    width: 100%;
    margin-top: 6px;
    resize: vertical;
  }
  .label {
    display: block;
    margin-top: var(--st-space-8);
    color: var(--st-text-secondary);
  }
  .hint {
    margin: 4px 0 0;
    color: var(--st-text-secondary);
  }
  .error {
    color: var(--vc-fail-ink);
  }
</style>
