<script lang="ts">
  import Dialog from '#lib/ui/Dialog.svelte';

  /** Asks before a tab with unsaved edits closes (§3.8, D1714). */
  let { title, onclose, onconfirm }: { title: string; onclose: () => void; onconfirm: () => void } =
    $props();
</script>

<Dialog title="Close {title}?" width={420} {onclose}>
  <p>Its unsaved edits are lost. Save them first with Save (⌘S), or close it anyway.</p>
  {#snippet actions()}
    <button type="button" class="st-btn" onclick={onclose}>Cancel</button>
    <button type="button" class="st-btn st-btn--primary" onclick={onconfirm}
      >Close without saving</button
    >
  {/snippet}
</Dialog>
