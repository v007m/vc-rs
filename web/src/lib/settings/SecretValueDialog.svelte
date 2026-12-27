<script lang="ts">
  import Caption from '#lib/ui/Caption.svelte';
  import Dialog from '#lib/ui/Dialog.svelte';

  /**
   * Asks for a Scratch Pad secret's value, and its name when it is new (D1704, D1723). The
   * value lives only in this password field until it is sent to the keychain; it is never
   * logged, kept or shown again.
   */
  let {
    name: given,
    onstore,
    onclose,
  }: {
    /** The secret being replaced; none for a new one. */
    name?: string | undefined;
    /** Stores the value; resolves true once stored, which closes the dialog. */
    onstore: (name: string, value: string) => Promise<boolean>;
    onclose: () => void;
  } = $props();

  const uid = $props.id();
  let name = $state('');
  let value = $state('');
  let busy = $state(false);
  let target = $derived(given ?? name.trim());
  let nameOk = $derived(/^[A-Za-z_][A-Za-z0-9_]*$/.test(target));

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!nameOk || value === '') return;
    busy = true;
    const stored = await onstore(target, value);
    busy = false;
    if (!stored) return;
    value = '';
    onclose();
  }
</script>

<Dialog
  title={given ? `Replace ${given}` : 'New Scratch Pad secret'}
  width={480}
  onclose={() => {
    value = '';
    onclose();
  }}
  onsubmit={(event) => void submit(event)}
>
  {#if !given}
    <label class="field">
      Name
      <input
        class="st-input vc-mono"
        autocomplete="off"
        spellcheck="false"
        placeholder="API_KEY"
        aria-invalid={name.trim() !== '' && !nameOk}
        aria-describedby="{uid}-name-c"
        bind:value={name}
      />
    </label>
    <Caption id="{uid}-name-c" text="Letters, digits and _, not starting with a digit." />
  {/if}
  <label class="field">
    Value
    <input
      class="st-input"
      type="password"
      autocomplete="new-password"
      spellcheck="false"
      aria-describedby="{uid}-value-c"
      bind:value
    />
  </label>
  <Caption
    id="{uid}-value-c"
    text={'Stored in your OS keychain. Vibranium never shows it again; use it as ${secret.NAME}.'}
  />
  {#snippet actions()}
    <button type="button" class="st-btn" onclick={onclose}>Cancel</button>
    <button type="submit" class="st-btn st-btn--primary" disabled={busy || !nameOk || !value}
      >{busy ? 'Storing…' : 'Store'}</button
    >
  {/snippet}
</Dialog>

<style>
  .field {
    display: grid;
    gap: 4px;
    color: var(--st-text-secondary);
  }
</style>
