<script lang="ts">
  import type { TagChip } from './tags.ts';

  /**
   * A test's tags as chips (D1520): a known namespace's tag shows its registry title and links
   * to its taxonomy entry in a new tab; any other tag is plain.
   */
  let { chips }: { chips: readonly TagChip[] } = $props();
</script>

{#if chips.length}
  <ul class="chips" aria-label="Tags">
    {#each chips as chip (chip.tag)}
      <li class="chip">
        {#if chip.link}
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an https link to a taxonomy outside the app -->
          <a href={chip.link} target="_blank" rel="noopener noreferrer">
            <span class="vc-mono">{chip.tag}</span>
            {#if chip.title}<span class="title">{chip.title}</span>{/if}
            <span class="vc-sr">(opens in a new tab)</span>
          </a>
        {:else}
          <span class="vc-mono">{chip.tag}</span>
          {#if chip.title}<span class="title">{chip.title}</span>{/if}
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip,
  .chip a {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .chip {
    min-height: 20px;
    padding: 0 8px;
    border-radius: var(--vc-radius-inner);
    background: var(--st-accent-soft);
    color: var(--st-text-primary);
    font-size: 12px;
  }
  .chip a {
    color: inherit;
    text-decoration: none;
  }
  .chip a:hover .title {
    text-decoration: underline;
  }
  .chip a:focus-visible {
    outline: 2px solid var(--st-accent);
    outline-offset: 2px;
    border-radius: 2px;
  }
  .title {
    color: var(--st-text-secondary);
  }
</style>
