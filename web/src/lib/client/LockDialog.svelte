<script lang="ts">
  import { untrack } from 'svelte';
  import { copyText } from '#lib/agents/clipboard.ts';
  import Caption from '#lib/ui/Caption.svelte';
  import Dialog from '#lib/ui/Dialog.svelte';
  import type { Row } from './apiForm.ts';
  import { secretNameProblem, secretRef, upperSnake, type SecretSink } from './secretSink.ts';
  import { message } from './tab.svelte.ts';

  /**
   * The header lock (§3.4, D1726, D1842): names a secret for the row's value and puts
   * `${secret.NAME}` in its place. In the Scratch Pad the value goes to the OS keychain; in a
   * project only the name is declared in `.env.schema` and the reference is copied, the value
   * being dropped from the request for `.env` or the secrets provider to give.
   */
  let {
    sink,
    row,
    onclose,
    onlocked,
  }: {
    sink: SecretSink;
    row: Row;
    onclose: () => void;
    /** The secret `name` is kept; the editor puts its reference in the row, if it is still there. */
    onlocked: (said: string, name: string) => void;
  } = $props();

  /** Where a project's secret gets its value checked; the Client does not go there (D1842). */
  const SETTINGS = 'Settings › Secrets shows whether it has a value.';
  const uid = $props.id();
  const values = $derived(sink.holds === 'values');
  // The suggestion is taken once, from the header's name when the dialog opens.
  let name = $state(untrack(() => upperSnake(row.name) || 'SECRET'));
  let busy = $state(false);
  let error = $state('');
  const problem = $derived(secretNameProblem(name.trim(), [], sink.holds));

  /** Cancel, Close and Escape; ignored while the value is being kept. */
  function close(): void {
    if (!busy) onclose();
  }

  async function lock(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const [chosen, value] = [name.trim(), values ? row.value : ''];
    if (problem || busy) return;
    busy = true;
    try {
      error = secretNameProblem(chosen, await sink.names(), sink.holds) ?? '';
      if (error) return;
      const said = await sink.keep([{ name: chosen, value }]);
      const copied = values ? '' : ` ${await copyText(secretRef(chosen))} ${SETTINGS}`;
      onlocked(`${said}${copied}`, chosen);
    } catch (failed) {
      error = message(failed);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  title="Lock {row.name || 'header'}"
  width={480}
  closable={!busy}
  onclose={close}
  onsubmit={(event) => void lock(event)}
>
  <label class="field">
    Secret name
    <input
      class="st-input vc-mono"
      autocomplete="off"
      spellcheck="false"
      aria-invalid={problem !== undefined}
      aria-describedby="{uid}-name-c"
      bind:value={name}
    />
  </label>
  <Caption
    id="{uid}-name-c"
    text={values
      ? `Stores the value in your OS keychain and sends ${secretRef(name.trim() || 'NAME')} in its place.`
      : `Puts ${secretRef(name.trim() || 'NAME')} in place of the value and copies the reference; saving the api declares the name in .env.schema. Set the value in .env or your secrets provider.`}
  />
  {#if problem && name.trim() !== ''}<p class="error">{problem}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#snippet actions()}
    <button type="button" class="st-btn" disabled={busy} onclick={close}>Cancel</button>
    <button type="submit" class="st-btn st-btn--primary" disabled={busy || problem !== undefined}
      >{busy ? 'Locking…' : values ? 'Store and lock' : 'Lock and copy'}</button
    >
  {/snippet}
</Dialog>

<style>
  .field {
    display: grid;
    gap: 4px;
    color: var(--st-text-secondary);
  }
  .error {
    margin: 6px 0 0;
    color: var(--vc-fail-ink);
  }
</style>
