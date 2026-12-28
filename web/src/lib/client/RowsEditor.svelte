<script lang="ts">
  import { MASKED } from '#lib/settings/port.ts';
  import type { Row } from './apiForm.ts';
  import LockDialog from './LockDialog.svelte';
  import { lockable, secretRef, type SecretSink } from './secretSink.ts';

  /**
   * A request's query parameters or headers, a row each. A row that is off is left out of the
   * call and the file; a value that reads a secret shows masked and cannot be edited. With a
   * sink, Lock turns a typed value into a secret (§3.4, D1726).
   */
  let {
    rows,
    noun,
    empty,
    onadd,
    onremove,
    lock,
  }: {
    rows: Row[];
    noun: string;
    empty: string;
    onadd: () => void;
    onremove: (at: number) => void;
    /** Where a locked value goes; none shows no Lock button. */
    lock?: SecretSink | undefined;
  } = $props();

  // raw: the row itself, so the lock writes the reference into the list it came from
  let locking: Row | undefined = $state.raw();
  let said = $state('');

  /**
   * Puts the reference to the secret `name` in the row that was locked, looked up in the rows
   * as they are now: when they were replaced meanwhile (the file read again), nothing is
   * touched and the line says where the reference goes.
   */
  function locked(done: string, name: string): void {
    const row = rows.find((found) => found === locking);
    locking = undefined;
    if (row) {
      row.value = secretRef(name);
      said = done;
      return;
    }
    said =
      lock?.holds === 'values'
        ? `The header changed while locking; ${name} is stored, put ${secretRef(name)} in the header.`
        : 'The header changed while locking; lock it again.';
  }
</script>

<table class="rows" aria-label={`${noun}s`}>
  <thead>
    <tr>
      <th scope="col">On</th>
      <th scope="col">Name</th>
      <th scope="col">Value</th>
      <th><span class="vc-sr">Actions</span></th>
    </tr>
  </thead>
  <tbody>
    {#each rows as row, i (i)}
      <tr>
        <td>
          <input
            type="checkbox"
            class="st-check"
            aria-label="Send {row.name || noun}"
            bind:checked={row.on}
          />
        </td>
        <td>
          <input
            class="st-input vc-mono"
            autocomplete="off"
            spellcheck="false"
            aria-label="{noun} name"
            readonly={row.value.includes(MASKED)}
            bind:value={row.name}
          />
        </td>
        <td>
          {#if row.value.includes(MASKED)}
            <span class="vc-mono masked"
              >{row.value}<span class="vc-sr">
                (reads a secret; change it in the api file)</span
              ></span
            >
          {:else}
            <input
              class="st-input vc-mono"
              autocomplete="off"
              spellcheck="false"
              aria-label="{row.name || noun} value"
              bind:value={row.value}
            />
          {/if}
        </td>
        <td class="act">
          {#if lock && lockable(row.value)}
            <button
              type="button"
              class="st-btn st-btn--ghost st-btn--sm"
              aria-label="Lock {row.name || noun}"
              onclick={() => (locking = row)}>Lock</button
            >
          {/if}
          <button
            type="button"
            class="st-btn st-btn--ghost st-btn--sm vc-btn--row-danger"
            aria-label="Remove {row.name || noun}"
            onclick={() => onremove(i)}>Remove</button
          >
        </td>
      </tr>
    {:else}
      <tr><td colspan="4" class="empty">{empty}</td></tr>
    {/each}
  </tbody>
</table>
<button type="button" class="st-btn st-btn--sm add" onclick={onadd}>Add {noun}</button>
{#if lock}
  <p class="said" role="status">{said}</p>
{/if}
{#if lock && locking}
  <LockDialog sink={lock} row={locking} onclose={() => (locking = undefined)} onlocked={locked} />
{/if}

<style>
  /* sized to its label like every other button, not stretched by a column parent */
  .add {
    align-self: flex-start;
    justify-self: start;
  }
  .rows {
    width: 100%;
    margin: 6px 0;
    border-collapse: collapse;
  }
  th {
    font-weight: 500;
    text-align: left;
    color: var(--st-text-tertiary);
    font-size: var(--vc-size-caption);
  }
  td {
    padding: 2px 6px 2px 0;
  }
  td .st-input {
    width: 100%;
  }
  .masked {
    letter-spacing: 1px;
  }
  .empty {
    color: var(--st-text-secondary);
  }
  .act {
    width: 1%;
    white-space: nowrap;
  }
  .said {
    margin: 0;
    color: var(--st-text-secondary);
  }
  .said:empty {
    display: none;
  }
</style>
