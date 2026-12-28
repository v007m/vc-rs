<script lang="ts">
  import Caption from '#lib/ui/Caption.svelte';
  import Dialog from '#lib/ui/Dialog.svelte';
  import { AUTH_KINDS, KIND_IDS, type AuthKindId } from './authKinds.ts';
  import type { NewAuth } from './newAuth.svelte.ts';

  /**
   * New auth… (D1726, D1844): a type, an ID and that type's fields, written into the config by
   * one guarded edit. A secret field writes `${secret.NAME}`; in the Scratch Pad its value goes
   * to the OS keychain, in a project only its name is declared in `.env.schema`.
   */
  let {
    auth,
    onclose,
    oncreated,
  }: {
    auth: NewAuth;
    onclose: () => void;
    oncreated: (id: string, said: string) => void;
  } = $props();

  /** A secret field whose name the keychain holds: left empty, the auth uses it (D1856). */
  const STORED = 'Stored; leave empty to use it';
  const uid = $props.id();
  const values = $derived(auth.holds === 'values');

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const made = await auth.create();
    if (made) oncreated(made.id, made.said);
  }

  /** Cancel, Close and Escape; ignored while adding, which works on the form as it was. */
  function close(): void {
    if (auth.saving) return;
    auth.clear();
    onclose();
  }
</script>

<Dialog
  title="New auth"
  width={560}
  closable={!auth.saving}
  onclose={close}
  onsubmit={(event) => void submit(event)}
>
  <div class="form">
    <label class="field">
      Type
      <select
        class="st-input"
        value={auth.kind}
        onchange={(e) => auth.choose(e.currentTarget.value as AuthKindId)}
      >
        {#each KIND_IDS as kind (kind)}<option value={kind}>{AUTH_KINDS[kind].label}</option>{/each}
      </select>
    </label>
    <label class="field">
      ID
      <input
        class="st-input vc-mono"
        autocomplete="off"
        spellcheck="false"
        placeholder="shopToken"
        bind:value={auth.id}
      />
    </label>
    {#each auth.fields as field (field.key)}
      {#if field.choices}
        <label class="field">
          {field.label}
          <select class="st-input" bind:value={auth.values[field.key]}>
            {#each field.choices as choice (choice)}<option value={choice}>{choice}</option>{/each}
          </select>
        </label>
      {:else if field.secret}
        <fieldset class="secret">
          <legend
            >{field.label}{field.optional
              ? values
                ? ' (optional)'
                : ' (optional: name it to add it)'
              : ''}</legend
          >
          {#if values && field.pem}
            <label class="field">
              Value
              <textarea
                class="st-input vc-mono"
                rows="3"
                autocomplete="off"
                spellcheck="false"
                aria-label="{field.label} value"
                placeholder={auth.isStored(field.key) ? STORED : ''}
                bind:value={auth.values[field.key]}></textarea>
            </label>
          {:else if values}
            <label class="field">
              Value
              <input
                class="st-input"
                type="password"
                autocomplete="new-password"
                spellcheck="false"
                aria-label="{field.label} value"
                placeholder={auth.isStored(field.key) ? STORED : ''}
                bind:value={auth.values[field.key]}
              />
            </label>
          {/if}
          <label class="field">
            Secret name
            <input
              class="st-input vc-mono"
              autocomplete="off"
              spellcheck="false"
              aria-label="{field.label} secret name"
              placeholder={auth.suggestion(field.key)}
              bind:value={() => auth.nameOf(field.key), (name) => (auth.names[field.key] = name)}
            />
          </label>
        </fieldset>
      {:else}
        <label class="field">
          {field.label}{field.optional ? ' (optional)' : ''}
          <input
            class="st-input vc-mono"
            autocomplete="off"
            spellcheck="false"
            placeholder={field.hint ?? ''}
            bind:value={auth.values[field.key]}
          />
        </label>
      {/if}
    {/each}
    <Caption
      id="{uid}-secrets-c"
      text={values
        ? 'Each secret goes to your OS keychain; the config reads it as ${secret.NAME} and no screen shows it again.'
        : 'The config reads each secret as ${secret.NAME}. Its name is declared in .env.schema; its value goes in .env or your secrets provider, never here.'}
    />
    {#if auth.error}<p class="error" role="alert">{auth.error}</p>{/if}
    <p class="problem" role="status">{auth.problem ?? ''}</p>
  </div>
  {#snippet actions()}
    <button type="button" class="st-btn" disabled={auth.saving} onclick={close}>Cancel</button>
    <button
      type="submit"
      class="st-btn st-btn--primary"
      aria-describedby="{uid}-secrets-c"
      disabled={auth.saving || auth.problem !== undefined}
      >{auth.saving ? 'Adding…' : 'Add auth'}</button
    >
  {/snippet}
</Dialog>

<style>
  .form {
    display: grid;
    gap: var(--st-space-12);
  }
  .field {
    display: grid;
    gap: 4px;
    color: var(--st-text-secondary);
  }
  .secret {
    display: grid;
    gap: var(--st-space-8);
    margin: 0;
    padding: 0;
    border: 0;
  }
  .secret legend {
    padding: 0 0 4px;
    font: var(--st-type-label);
    letter-spacing: var(--st-tracking-label);
    color: var(--st-text-tertiary);
  }
  .problem,
  .error {
    margin: 0;
  }
  .problem {
    color: var(--st-text-secondary);
  }
  .problem:empty {
    display: none;
  }
  .error {
    color: var(--vc-fail-ink);
  }
</style>
