<script lang="ts">
  import Caption from '#lib/ui/Caption.svelte';
  import { FIELDS } from './configEdits.ts';
  import type { ConfigForm } from './configForm.svelte.ts';

  /**
   * The project config's General rows: its name and run defaults, each with a caption saying
   * what it controls and its default (D763).
   */
  let { form, busy }: { form: ConfigForm; busy: boolean } = $props();

  const uid = $props.id();
</script>

<fieldset>
  <legend>General</legend>
  <div class="field">
    <label for="{uid}-project">Project</label>
    <input
      id="{uid}-project"
      class="st-input"
      autocomplete="off"
      aria-describedby="{uid}-project-c"
      disabled={busy}
      bind:value={form.draft.project}
    />
    <Caption
      id="{uid}-project-c"
      text="The name shown in reports and on the server. Default vibranium."
    />
  </div>
  {#each FIELDS as field (field.key)}
    <div class="field">
      <label for="{uid}-{field.key}">{field.label}</label>
      <input
        id="{uid}-{field.key}"
        class="st-input vc-mono"
        autocomplete="off"
        inputmode={field.kind === 'number' ? 'numeric' : 'text'}
        placeholder={field.hint}
        aria-describedby="{uid}-{field.key}-c"
        disabled={busy}
        bind:value={form.draft.fields[field.key]}
      />
      <Caption id="{uid}-{field.key}-c" text={field.caption} />
    </div>
  {/each}
</fieldset>

<style>
  /* Settings rows (D603), as the rest of the form draws them: a label, the field, and its
     caption under the field; the rule between two rows is inset by 12px at both ends. */
  fieldset {
    display: grid;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    padding: 0 0 4px;
    font: var(--st-type-label);
    letter-spacing: var(--st-tracking-label);
    color: var(--st-text-tertiary);
  }
  .field {
    position: relative;
    display: grid;
    grid-template-columns: 120px minmax(0, 320px);
    column-gap: 8px;
    align-items: center;
    min-height: 44px;
    padding: 7px 12px;
    color: var(--st-text-secondary);
  }
  .field :global(.vc-caption) {
    grid-column: 2;
  }
  .field + .field::before {
    content: '';
    position: absolute;
    inset: 0 12px auto;
    border-top: 1px solid var(--st-chrome-separator);
  }
</style>
