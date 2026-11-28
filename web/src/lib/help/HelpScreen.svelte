<script lang="ts">
  import { filterTopics, helpGroups, type HelpGroup } from './topics.ts';

  /**
   * Settings › Help (D764): every screen, control and shortcut, grouped by where it lives, each
   * with what it does and how to reach it. The field narrows them to the entries holding every
   * word typed.
   */
  let { groups = helpGroups }: { groups?: readonly HelpGroup[] } = $props();

  const uid = $props.id();
  let query = $state('');
  const shown = $derived(filterTopics(groups, query));
</script>

<div class="help">
  <p class="intro">
    What each part of the app does and how to reach it. ⌘ is Ctrl on Windows and Linux.
  </p>

  <div class="filter">
    <label class="vc-sr" for="{uid}-q">Filter help</label>
    <input
      id="{uid}-q"
      class="st-input"
      type="search"
      placeholder="Filter help"
      autocomplete="off"
      bind:value={query}
    />
  </div>

  {#each shown as group (group.id)}
    <section class="group" aria-labelledby="{uid}-{group.id}">
      <h2 class="st-title3" id="{uid}-{group.id}">{group.title}</h2>
      <dl>
        {#each group.entries as item (item.name)}
          <div class="row">
            <dt>{item.name}</dt>
            <dd>{item.what}</dd>
            <dd class="how">{item.how}</dd>
          </div>
        {/each}
      </dl>
    </section>
  {:else}
    <div class="empty" role="status">
      <p>Nothing in Help matches “{query.trim()}”.</p>
      <button class="st-btn st-btn--sm" type="button" onclick={() => (query = '')}
        >Clear filter</button
      >
    </div>
  {/each}
</div>

<style>
  .help {
    display: grid;
    gap: 16px;
    max-width: 960px;
  }
  .intro {
    margin: 0;
    color: var(--st-text-secondary);
  }
  .filter .st-input {
    width: min(100%, 360px);
  }
  .group h2 {
    margin: 0 12px 4px;
  }
  dl {
    margin: 0;
  }
  /* a flat row, its hairline 12px short of both ends (D669) */
  .row {
    padding: 12px;
    background: linear-gradient(var(--st-chrome-separator), var(--st-chrome-separator)) no-repeat
      12px 100% / calc(100% - 24px) 1px;
  }
  dt {
    font: var(--st-type-headline);
    color: var(--st-text-primary);
  }
  dd {
    margin: 4px 0 0;
    max-width: 72ch;
  }
  .how {
    font: var(--st-type-caption);
    color: var(--st-text-secondary);
  }
  .empty {
    display: grid;
    justify-items: start;
    gap: 8px;
    padding: 12px;
    color: var(--st-text-secondary);
  }
  .empty p {
    margin: 0;
  }
</style>
