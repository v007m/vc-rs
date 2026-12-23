<script lang="ts">
  import Icon from '#lib/shell/Icon.svelte';
  import { TreeFocus } from '#lib/tree/focus.svelte.ts';
  import type { FileGroup } from './catalog.ts';

  let {
    groups,
    selected,
    current,
    onopen,
    ontoggle,
  }: {
    groups: readonly FileGroup[];
    selected: ReadonlySet<string>;
    current: string | undefined;
    onopen: (id: string) => void;
    ontoggle: (id: string) => void;
  } = $props();

  let tree: HTMLUListElement | undefined = $state();
  const focus = new TreeFocus({
    branches: () =>
      groups.map((g) => ({ key: fileKey(g.fileId), leaves: g.tests.map((t) => t.id) })),
    root: () => tree,
    onleaf: (key, press) => (press === ' ' ? ontoggle(key) : onopen(key)),
  });

  /** The tree key of a file; test keys are full IDs, which always have a `#`. */
  function fileKey(fileId: string): string {
    return `file:${fileId}`;
  }
</script>

<ul class="tree" role="tree" aria-label="Tests" aria-multiselectable="true" bind:this={tree}>
  {#each groups as group (group.fileId)}
    {@const key = fileKey(group.fileId)}
    {@const open = focus.isOpen(key)}
    <li
      role="treeitem"
      aria-expanded={open}
      aria-level={1}
      aria-selected={false}
      tabindex={focus.tabKey === key ? 0 : -1}
      data-key={key}
      onclick={() => focus.setOpen(key, !open)}
      onfocus={() => (focus.focusKey = key)}
      onkeydown={focus.onkeydown}
    >
      <span class="row file">
        <Icon name="chevron" class="vc-chev {open ? '' : 'is-closed'}" />
        <span class="vc-mono">{group.fileId}</span>
        <span class="count">{group.tests.length}</span>
      </span>
      {#if open}
        <ul role="group">
          {#each group.tests as test (test.id)}
            {@const on = selected.has(test.id)}
            <li
              role="treeitem"
              aria-level={2}
              aria-selected={on}
              aria-current={current === test.id ? 'true' : undefined}
              tabindex={focus.tabKey === test.id ? 0 : -1}
              data-key={test.id}
              onclick={(event) => {
                event.stopPropagation();
                focus.focusKey = test.id;
                onopen(test.id);
              }}
              onfocus={() => (focus.focusKey = test.id)}
              onkeydown={focus.onkeydown}
            >
              <span class="row test" class:current={current === test.id}>
                <span
                  class="check"
                  class:on
                  aria-hidden="true"
                  onclick={(event) => {
                    event.stopPropagation();
                    ontoggle(test.id);
                  }}
                ></span>
                <span class="vc-mono">{test.local}</span>
                <span class="name">{test.name}</span>
                {#if test.skipped}<span class="st-badge vc-blocked">skipped</span>{/if}
                {#each test.chips as chip (chip.tag)}<span class="st-badge" title={chip.title}
                    >{chip.tag}</span
                  >{/each}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </li>
  {/each}
</ul>

<style>
  .tree,
  .tree ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  [role='treeitem'] {
    border-radius: var(--vc-radius-inner);
    cursor: pointer;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 32px;
    padding: 0 10px;
    border-radius: var(--vc-radius-inner);
  }
  .row:hover {
    background: var(--st-surface-wash);
  }
  .file {
    font-weight: 600;
  }
  .test {
    padding-left: 28px;
  }
  .test.current {
    background: var(--st-accent-soft);
  }
  .count {
    margin-left: auto;
    color: var(--st-text-tertiary);
    font-weight: 400;
  }
  .row .vc-mono {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row .st-badge {
    flex: none;
  }
  .name {
    flex: 1 1 auto;
    min-width: 0;
    color: var(--st-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* drawn like Strata's .st-check, so it matches every other checkbox (D668) */
  .check {
    display: inline-grid;
    place-items: center;
    width: 16px;
    height: 16px;
    flex: none;
    border-radius: var(--st-radius-xs);
    background: var(--st-surface-input-on-card);
    box-shadow: var(--st-emboss);
  }
  .check.on {
    background: var(--st-accent);
  }
  .check.on::after {
    content: '';
    width: 8px;
    height: 4px;
    border: 2px solid var(--st-text-on-accent);
    border-top: 0;
    border-right: 0;
    transform: translateY(-1px) rotate(-45deg);
  }
</style>
