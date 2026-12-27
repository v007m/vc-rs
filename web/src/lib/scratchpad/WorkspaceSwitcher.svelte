<script lang="ts">
  import Icon from '#lib/shell/Icon.svelte';
  import type { ProjectStatus } from '#lib/shell/project.svelte.ts';
  import Menu from '#lib/ui/Menu.svelte';
  import type { Toasts } from '#lib/ui/toasts.svelte.ts';
  import { workspaceAsk, workspaceItems, type ShellPort } from './shell.ts';

  /**
   * The Client sidebar's header (D1692, D1712): the open workspace, the Scratch Pad or a
   * project, and a menu that asks the desktop shell to switch. A browser cannot switch, so it
   * says how to open a project instead.
   */
  let {
    project,
    port,
    toasts,
  }: {
    project: Pick<ProjectStatus, 'name' | 'scratchpad' | 'shell' | 'recent'>;
    port: ShellPort;
    toasts: Pick<Toasts, 'show'>;
  } = $props();

  const items = $derived(workspaceItems(project));
  const name = $derived(project.scratchpad ? 'Scratch Pad' : project.name || 'Project');

  async function pick(id: string): Promise<void> {
    const ask = workspaceAsk(id);
    if (!ask) {
      toasts.show(
        'Open a project with `vc ui --project <folder>`, or `vc init` in a new folder.',
        'done',
      );
      return;
    }
    const failed = await port(ask);
    if (failed) toasts.show(failed, 'error');
  }
</script>

<div class="ws">
  <Menu label="Switch workspace: {name}" {items} button="ws-btn" onpick={(id) => void pick(id)}>
    <span class="ws-ic"><Icon name={project.scratchpad ? 'pad' : 'folder'} small /></span>
    <b>{name}</b>
    {#if project.scratchpad}<small>no project</small>{/if}
    <Icon name="chevron" small />
  </Menu>
</div>

<style>
  .ws {
    padding: 0 var(--st-space-8) var(--st-space-8);
  }
  .ws :global(.ws-btn) {
    display: flex;
    align-items: center;
    gap: var(--st-space-8);
    width: 100%;
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--st-radius-capsule);
    background: none;
    color: var(--st-text-primary);
    cursor: pointer;
    text-align: left;
  }
  .ws :global(.ws-btn:hover) {
    background: var(--st-chrome-hover);
  }
  .ws-ic {
    display: grid;
    flex: none;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 7px;
    background: var(--st-accent);
    color: var(--st-text-on-accent);
  }
  b {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font: var(--st-type-body-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    color: var(--st-text-tertiary);
    font: var(--st-type-micro);
  }
</style>
