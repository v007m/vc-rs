<script lang="ts">
  import { resolve } from '$app/paths';
  import { copyText } from '#lib/agents/clipboard.ts';
  import Screen from '#lib/Screen.svelte';
  import Icon from '#lib/shell/Icon.svelte';
  import type { ShellKind } from '#lib/shell/project.svelte.ts';
  import Glyph from '#lib/ui/Glyph.svelte';
  import type { ShellPort } from './shell.ts';

  /**
   * What a test space shows in the Scratch Pad (D1686): tests need a project. The desktop app
   * opens or creates one through its own pickers (`RequestShell`, D1687); a browser tab, which
   * cannot show a folder picker, shows the commands instead.
   */
  let { shell, port }: { shell: ShellKind; port: ShellPort } = $props();

  const commands = ['vc ui --project ~/code/shop', 'vc init'];
  let said = $state('');

  async function ask(what: 'open-project' | 'new-project'): Promise<void> {
    said = (await port(what)) ?? '';
  }

  async function copy(text: string): Promise<void> {
    said = await copyText(text);
  }
</script>

<Screen title="Tests need a project">
  <section class="needs vc-empty" aria-labelledby="needs-h">
    <Icon name="flow" />
    <h2 id="needs-h" class="title">Tests need a project</h2>
    <p class="caption">
      A project is a folder with <code>vibranium.config.yaml</code>: your apis, tests and runs, kept
      in git. The Client works without one.
    </p>
    {#if shell === 'desktop'}
      <div class="starts">
        <button type="button" class="st-btn" onclick={() => void ask('open-project')}
          >Open project…</button
        >
        <button type="button" class="st-btn st-btn--primary" onclick={() => void ask('new-project')}
          >New project…</button
        >
      </div>
    {:else}
      <p class="caption">Open one with <code>vc ui</code>, or create one in its folder:</p>
      <ul class="cmds" aria-label="Commands">
        {#each commands as command (command)}
          <li class="cmd">
            <code class="vc-mono">{command}</code>
            <button
              type="button"
              class="st-btn st-btn--sm"
              aria-label="Copy {command}"
              onclick={() => void copy(command)}><Glyph name="copy" /></button
            >
          </li>
        {/each}
      </ul>
    {/if}
    <p class="caption" role="status">{said}</p>
    <a class="back" href={resolve('/client')}>Back to the Client (⌘1)</a>
  </section>
</Screen>

<style>
  /* Strata's empty state (D609, D658): icon, title, caption, at most two buttons, one column */
  .needs {
    margin: auto;
    width: min(100%, 440px);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--st-space-6);
    padding: var(--st-space-24);
    text-align: center;
    color: var(--st-text-tertiary);
  }
  .needs > :global(svg) {
    width: 28px;
    height: 28px;
    margin-bottom: var(--st-space-4);
  }
  .title {
    margin: 0;
    font: var(--st-type-title3);
    color: var(--st-text-primary);
  }
  .caption {
    margin: 0;
    max-width: 44ch;
    font: var(--st-type-caption);
    color: var(--st-text-secondary);
  }
  .caption:empty {
    display: none;
  }
  .starts {
    display: flex;
    gap: var(--st-space-8);
    margin-top: var(--st-space-6);
  }
  .cmds {
    display: grid;
    gap: var(--st-space-6);
    width: 100%;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .cmd {
    display: flex;
    align-items: center;
    gap: var(--st-space-8);
    padding: var(--st-space-6) var(--st-space-6) var(--st-space-6) var(--st-space-12);
    border-radius: var(--st-radius-md);
    background: var(--st-surface-wash);
    text-align: start;
  }
  .cmd code {
    flex: 1;
    color: var(--st-text-primary);
  }
  .back {
    font: var(--st-type-caption);
  }
</style>
