<script lang="ts">
  import { MASKED } from '#lib/settings/port.ts';
  import Glyph from '#lib/ui/Glyph.svelte';
  import { copyText } from './clipboard.ts';
  import type { McpLink } from './desk.svelte.ts';

  let { link, error }: { link: McpLink | undefined; error: string | undefined } = $props();
  let shown = $state(false);
  let copied = $state('');
  /** Which value was copied last, so its button shows the check. */
  let which = $state('');

  /** The MCP server entry for this vc ui, as Claude Code's `.mcp.json` takes it. */
  function config(url: string, token: string): string {
    const server = { type: 'http', url, headers: { Authorization: `Bearer ${token}` } };
    return JSON.stringify({ mcpServers: { vibranium: server } }, null, 2);
  }

  async function copy(key: string, text: string): Promise<void> {
    copied = await copyText(text);
    which = copied === 'Copied.' ? key : '';
  }
</script>

{#if link}
  <dl class="fields">
    <dt>MCP URL</dt>
    <dd>
      <code class="vc-mono">{link.url}</code>
      <button
        class="st-btn st-btn--sm"
        type="button"
        aria-label="Copy the MCP URL"
        onclick={() => copy('url', link.url)}
        ><Glyph name={which === 'url' ? 'check' : 'copy'} />Copy</button
      >
    </dd>
    <dt>Agent token</dt>
    <dd>
      <code class="vc-mono">{shown ? link.token : MASKED}</code>
      <button
        class="st-btn st-btn--sm"
        type="button"
        aria-pressed={shown}
        onclick={() => (shown = !shown)}>Show token</button
      >
      <button
        class="st-btn st-btn--sm"
        type="button"
        aria-label="Copy the agent token"
        onclick={() => copy('token', link.token)}
        ><Glyph name={which === 'token' ? 'check' : 'copy'} />Copy</button
      >
    </dd>
  </dl>
  <p>Add this server to the agent’s MCP config, such as <code>.mcp.json</code> for Claude Code:</p>
  <div class="code">
    <pre class="vc-mono">{config(link.url, shown ? link.token : MASKED)}</pre>
    <button
      class="st-btn st-btn--sm"
      type="button"
      aria-label="Copy the MCP config"
      onclick={() => copy('config', config(link.url, link.token))}
      ><Glyph name={which === 'config' ? 'check' : 'copy'} />Copy</button
    >
  </div>
  <p class="lead">
    The token changes each time vc ui starts. It opens only <code>/mcp</code>, where the agent
    policy applies; keep it out of the repo.
  </p>
{:else if error}
  <p class="error" role="alert">Could not load the agent token: {error}</p>
{:else}
  <p class="lead">Loading the agent token…</p>
{/if}
<p class="note" role="status">{copied}</p>

<style>
  p {
    margin: 0;
  }
  .lead,
  .note {
    color: var(--st-text-secondary);
  }
  .error {
    color: var(--vc-fail);
  }
  .fields {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 16px;
    align-items: center;
    margin: 0;
  }
  dd {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    margin: 0;
    min-width: 0;
  }
  code {
    overflow-wrap: anywhere;
  }
  .code {
    display: flex;
    gap: 8px;
    align-items: start;
    width: 100%;
  }
  pre {
    flex: 1;
    margin: 0;
    padding: 12px;
    border-radius: var(--vc-radius-inner);
    background: var(--st-surface-wash);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
