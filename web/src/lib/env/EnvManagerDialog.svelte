<script lang="ts">
  import Icon from '#lib/shell/Icon.svelte';
  import Dialog from '#lib/ui/Dialog.svelte';
  import { cellKey } from './envGrid.ts';
  import type { EnvManager } from './envManager.svelte.ts';

  /**
   * Manage environments (§3.6, D1699, D1722): variables as rows, the config's own vars and
   * each environment as columns. Cells, names and new environments are written to
   * `vibranium.config.yaml` by one guarded `EditFile`; a masked secret stays locked.
   */
  let {
    manager,
    onclose,
    onsaved,
  }: { manager: EnvManager; onclose: () => void; onsaved: () => void } = $props();

  let name = $state('');
  let nameProblem: string | undefined = $state();
  let busy = $derived(manager.state === 'loading' || manager.state === 'saving');
  let grid = $derived(manager.draft);

  function add(event: SubmitEvent): void {
    event.preventDefault();
    nameProblem = manager.addVariable(name.trim());
    if (nameProblem === undefined) name = '';
  }

  async function save(): Promise<void> {
    if (await manager.save()) onsaved();
  }
</script>

<Dialog title="Manage environments" {onclose} width={880}>
  <p class="intro">
    Each column is an environment (a profile); <strong>All</strong> is the config's own
    <code>vars</code>, which an environment's value replaces. Write <code>{'${secret.NAME}'}</code> for
    a secret.
  </p>
  {#if manager.error}<p class="error" role="alert">{manager.error}</p>{/if}
  {#if manager.state === 'conflict'}
    <div class="vc-banner" role="alert">
      <span class="vc-grow">Not saved: <code>vibranium.config.yaml</code> changed on disk.</span>
      <button type="button" class="st-btn st-btn--sm" onclick={() => void manager.open()}
        >Reload from disk</button
      >
    </div>
  {/if}
  {#if grid}
    <div class="scroll">
      <table class="vc-table grid" aria-busy={busy}>
        <caption class="vc-sr">Variables by environment</caption>
        <thead>
          <tr>
            <th scope="col">Variable</th>
            {#each grid.columns as column, at (column.key)}
              <th scope="col">
                {#if at === 0}
                  All
                {:else}
                  <input
                    class="st-input st-input--sm vc-mono"
                    aria-label={column.at === undefined
                      ? 'Name of the new environment'
                      : `Name of environment ${column.id}`}
                    placeholder="euWest"
                    autocomplete="off"
                    spellcheck="false"
                    value={column.id}
                    oninput={(event) => manager.rename(column.key, event.currentTarget.value)}
                  />
                {/if}
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each grid.vars as variable (variable)}
            <tr>
              <th scope="row" class="vc-mono">{variable}</th>
              {#each grid.columns as column (column.key)}
                {@const key = cellKey(variable, column.key)}
                {@const where = column.id || 'All'}
                <td>
                  {#if grid.locked.has(key)}
                    <span
                      class="locked vc-mono"
                      title="Set elsewhere or a secret: edit it in the file"
                      ><Icon name="lock" /><span class="vc-sr"
                        >{variable} in {where}, locked:
                      </span>{grid.cells[key]}</span
                    >
                  {:else}
                    <input
                      class="st-input st-input--sm vc-mono"
                      aria-label="{variable} in {where}"
                      autocomplete="off"
                      spellcheck="false"
                      bind:value={grid.cells[key]}
                    />
                  {/if}
                </td>
              {/each}
            </tr>
          {:else}
            <tr><td colspan={grid.columns.length + 1} class="quiet">No variables yet.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
    <form class="add" onsubmit={add}>
      <input
        class="st-input vc-mono"
        aria-label="New variable name"
        placeholder="ordersUrl"
        autocomplete="off"
        spellcheck="false"
        aria-invalid={nameProblem !== undefined}
        bind:value={name}
        oninput={() => (nameProblem = undefined)}
      />
      <button type="submit" class="st-btn" disabled={!name.trim()}>Add variable</button>
      <button type="button" class="st-btn" onclick={() => manager.addEnvironment()}
        ><Icon name="plus" />Add environment</button
      >
      {#if nameProblem}<p class="error">{nameProblem}</p>{/if}
    </form>
  {:else if manager.state === 'loading'}
    <p class="quiet">Loading…</p>
  {/if}
  {#snippet actions()}
    <p class="status" role="status">
      {#if manager.problem && manager.edits.length > 0}
        {manager.problem}
      {:else if manager.saved}
        Saved. {manager.saved.problems === 0
          ? 'The project checks clean.'
          : `The project has ${manager.saved.problems} problem${manager.saved.problems === 1 ? '' : 's'}.`}
      {:else if manager.edits.length > 0}
        {manager.edits.length} change{manager.edits.length === 1 ? '' : 's'} not saved.
      {/if}
    </p>
    <button type="button" class="st-btn" onclick={onclose}>Close</button>
    <button
      type="button"
      class="st-btn st-btn--primary"
      disabled={busy || manager.edits.length === 0 || manager.problem !== undefined}
      onclick={() => void save()}>{manager.state === 'saving' ? 'Saving…' : 'Save'}</button
    >
  {/snippet}
</Dialog>

<style>
  .intro,
  .quiet,
  .status {
    margin: 0;
    color: var(--st-text-secondary);
  }
  .status {
    flex: 1 1 200px;
  }
  .scroll {
    overflow: auto;
    max-height: 50vh;
  }
  .grid th,
  .grid td {
    vertical-align: middle;
  }
  .grid input {
    width: 100%;
    min-width: 120px;
  }
  .locked {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    color: var(--st-text-secondary);
  }
  .locked > :global(.st-icon) {
    width: 12px;
    height: 12px;
  }
  .add {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .add input {
    flex: 0 1 240px;
    min-width: 0;
  }
  .add .error {
    flex-basis: 100%;
  }
  .error {
    margin: 0;
    color: var(--vc-fail);
  }
</style>
