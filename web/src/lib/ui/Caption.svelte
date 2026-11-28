<script lang="ts">
  import type { Snippet } from 'svelte';

  /**
   * The one caption under a setting or control (D763): a plain sentence saying what it controls
   * and its default, in Strata's caption type and secondary ink. Give it an `id` and point the
   * control's `aria-describedby` at it, so a screen reader reads it with the control.
   */
  let { id, text, children }: { id?: string; text?: string; children?: Snippet } = $props();
</script>

<p class="vc-caption" {id}>
  {#if children}{@render children()}{:else}{text}{/if}
</p>

<style>
  .vc-caption {
    margin: var(--st-space-2) 0 0;
    max-width: 64ch;
    font: var(--st-type-caption);
    color: var(--st-text-secondary);
  }
  .vc-caption :global(code) {
    font-family: var(--st-font-mono);
  }
</style>
