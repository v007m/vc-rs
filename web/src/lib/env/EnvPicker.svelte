<script lang="ts">
  import { resolve } from '$app/paths';
  import { chordHint } from '#lib/client/keys.ts';
  import Icon from '#lib/shell/Icon.svelte';
  import type { ProjectStatus } from '#lib/shell/project.svelte.ts';
  import { growFrom, shrinkInto } from '#lib/ui/anchor.ts';
  import Glyph from '#lib/ui/Glyph.svelte';
  import Menu from '#lib/ui/Menu.svelte';
  import { tick, untrack } from 'svelte';
  import { activeLabel, isEnvKey, isLive, matching } from './env.ts';
  import type { EnvVars } from './envVars.svelte.ts';
  import ExplainDialog from './ExplainDialog.svelte';

  /**
   * The env pill and its popover (docs/design/projectless-client.md §3.6, D504, D1699): find
   * and pick the main profile, see the active vars with the layer each came from (secrets
   * masked by the engine), stack layers, reach the Globals and explain the merged config.
   * ⌘E (Ctrl+E) opens it on every screen.
   */
  let { project, env }: { project: ProjectStatus; env?: EnvVars | undefined } = $props();

  const uid = $props.id();
  let open = $state(false);
  let closing = $state(false);
  let explaining = $state(false);
  let query = $state('');
  let root: HTMLElement | undefined = $state();
  let pill: HTMLButtonElement | undefined = $state();
  let pop: HTMLElement | undefined = $state();
  let find: HTMLInputElement | undefined = $state();
  let active = $derived(project.active);
  let label = $derived(activeLabel(active));
  let found = $derived(matching(project.profiles, query));
  let spare = $derived(project.profiles.filter((profile) => !active.includes(profile)));
  let live = $derived(active.some(isLive));
  let hint = $derived(chordHint('env', project.shell));

  $effect(() => {
    const profiles = active;
    if (open && env) untrack(() => void env.load(profiles));
  });

  async function show(): Promise<void> {
    open = true;
    closing = false;
    await tick();
    if (pop) growFrom(pop, pill);
    (find ?? pop)?.focus();
  }

  function hide(refocus = true): void {
    if (refocus) pill?.focus();
    const done = () => {
      open = closing = false;
      query = '';
    };
    if (!pop) return done();
    closing = true;
    shrinkInto(pop, pill, done);
  }

  function toggle(): void {
    if (open && !closing) hide();
    else void show();
  }

  function onkeydown(event: KeyboardEvent): void {
    if (explaining) return;
    if (isEnvKey(event)) {
      event.preventDefault();
      toggle();
    } else if (event.key === 'Escape' && open && !closing) {
      event.preventDefault();
      hide();
    }
  }

  /** Arrows move between the profiles; Enter or Space picks the focused one, as a button does. */
  function move(event: KeyboardEvent): void {
    const step: Record<string, number> = { ArrowDown: 1, ArrowUp: -1 };
    const by = step[event.key];
    if (by === undefined) return;
    event.preventDefault();
    const all = [...(pop?.querySelectorAll<HTMLElement>('[role="option"]') ?? [])];
    const at = all.indexOf(document.activeElement as HTMLElement);
    all[(at + by + all.length) % all.length]?.focus();
  }
</script>

<svelte:window
  {onkeydown}
  onpointerdown={(event) => {
    if (open && !closing && !explaining && !root?.contains(event.target as Node)) hide(false);
  }}
/>

<span class="env" bind:this={root}>
  <button
    type="button"
    class="env-pill"
    class:is-live={live}
    aria-haspopup="dialog"
    aria-expanded={open && !closing}
    aria-controls="{uid}-env"
    title="Environment ({hint})"
    bind:this={pill}
    onclick={toggle}
  >
    <span class="env-cap">Env</span>
    <span class="tint-dot" data-p={project.profile} aria-hidden="true"></span>
    <span class="env-name">{label}</span>
    {#if live}<span class="vc-sr">, live data</span>{/if}
    <Icon name="chevron" />
  </button>
  {#if open}
    <div
      class="pop st-overlay vc-anchored"
      id="{uid}-env"
      role="dialog"
      aria-label="Environment"
      tabindex="-1"
      inert={closing}
      bind:this={pop}
    >
      {#if project.profiles.length === 0}
        <div class="none-yet">
          <p class="title">No environments</p>
          <p class="caption">Environments live in <code>vibranium.config.yaml</code>.</p>
          <a class="st-btn st-btn--sm" href={resolve('/settings')} onclick={() => hide(false)}
            >Set up this folder</a
          >
        </div>
      {:else}
        <input
          class="st-input find"
          type="search"
          placeholder="Find an environment"
          aria-label="Find an environment"
          autocomplete="off"
          spellcheck="false"
          bind:value={query}
          bind:this={find}
          onkeydown={(event) => {
            if (event.key === 'ArrowDown') move(event);
          }}
        />
        <div class="list" role="listbox" aria-label="Environments" tabindex="-1" onkeydown={move}>
          {#each found as profile (profile)}
            <button
              type="button"
              role="option"
              class="opt"
              aria-selected={profile === project.profile}
              tabindex="-1"
              onclick={() => project.useProfile(profile)}
            >
              <span class="tint-dot" data-p={profile} aria-hidden="true"></span>
              <span class="t">{profile}</span>
              {#if profile === project.defaultProfile}<span class="cap">default</span>{/if}
              {#if isLive(profile)}<span class="live">LIVE · PROD</span>{/if}
              {#if profile === project.profile}<Glyph name="check" />{/if}
            </button>
          {:else}
            <p class="quiet">No environment matches “{query.trim()}”.</p>
          {/each}
        </div>
        <section class="sec" aria-labelledby="{uid}-vars-h">
          <h3 id="{uid}-vars-h">
            Active variables · {label}<span class="r">highest layer wins</span>
          </h3>
          {#if env?.error}<p class="error" role="alert">{env.error}</p>{/if}
          <table class="vars" aria-busy={env?.loading ?? false}>
            <thead class="vc-sr">
              <tr><th scope="col">Name</th><th scope="col">Value</th><th scope="col">Layer</th></tr>
            </thead>
            <tbody>
              {#each env?.vars ?? [] as row (row.name)}
                <tr>
                  <th scope="row">{row.name}</th>
                  <td class="v" title={row.secret ? 'A secret: shown masked' : row.value}>
                    {#if row.secret}<Icon name="lock" /><span class="vc-sr"
                        >secret, masked:
                      </span>{/if}{row.value}
                  </td>
                  <td class="from">{row.from}</td>
                </tr>
              {:else}
                <tr>
                  <td colspan="3" class="quiet"
                    >{env?.loading ? 'Loading…' : 'No variables set.'}</td
                  >
                </tr>
              {/each}
            </tbody>
          </table>
        </section>
        <section class="sec" aria-labelledby="{uid}-layers-h">
          <h3 id="{uid}-layers-h">Layers<span class="r">later ones win</span></h3>
          <div class="chips">
            {#each active as profile, at (profile)}
              <span class="chip">
                {profile}
                {#if at > 0}
                  <button
                    type="button"
                    class="st-icon-btn st-icon-btn--sm"
                    aria-label="Remove layer {profile}"
                    onclick={() => project.removeLayer(profile)}><Icon name="x" /></button
                  >
                {/if}
              </span>
            {/each}
            {#if spare.length > 0}
              <Menu
                label="Add layer"
                items={spare.map((profile) => ({ id: profile, label: profile }))}
                onpick={(profile) => project.addLayer(profile)}
                button="st-btn st-btn--ghost st-btn--sm"><Icon name="plus" />Add layer</Menu
              >
            {/if}
          </div>
        </section>
        <section class="sec" aria-labelledby="{uid}-globals-h">
          <h3 id="{uid}-globals-h">
            Globals<span class="r"
              >{env?.globals ?? 0} var{env?.globals === 1 ? '' : 's'}, every project</span
            >
          </h3>
          <a href={resolve('/settings/user')} onclick={() => hide(false)}>Edit in Your settings</a>
        </section>
        <div class="foot">
          <button
            type="button"
            class="st-btn st-btn--ghost st-btn--sm"
            onclick={() => (explaining = true)}>Explain merged config</button
          >
        </div>
      {/if}
    </div>
  {/if}
  {#if explaining && env}
    <ExplainDialog {label} values={env.values} onclose={() => (explaining = false)} />
  {/if}
</span>

<style>
  .env {
    position: relative;
    display: inline-flex;
    min-width: 0;
  }
  .env-pill {
    border: 0;
    cursor: pointer;
  }
  .env-pill > :global(.st-icon) {
    width: 12px;
    height: 12px;
    color: var(--st-text-secondary);
  }
  .pop {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: var(--st-z-popover, 30);
    width: min(380px, calc(100vw - 24px));
    max-height: min(560px, calc(100vh - 80px));
    overflow: auto;
    padding: var(--st-space-8);
  }
  .find {
    width: 100%;
    margin-bottom: var(--st-space-4);
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 34px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--vc-radius-overlay-item);
    background: transparent;
    color: var(--st-text-primary);
    font: var(--st-type-body);
    text-align: left;
    cursor: pointer;
  }
  .opt:hover,
  .opt:focus-visible {
    background: var(--st-surface-wash);
  }
  .opt[aria-selected='true'] {
    background: var(--st-accent-soft);
  }
  .opt .t {
    flex: 1;
    font-weight: var(--st-weight-semibold);
  }
  .opt .cap,
  .sec h3 .r {
    font: var(--st-type-caption);
    color: var(--st-text-secondary);
  }
  .opt > :global(.vc-glyph) {
    color: var(--st-accent);
  }
  .live {
    display: inline-flex;
    align-items: center;
    height: 18px;
    padding: 0 7px;
    border-radius: var(--st-radius-capsule);
    background: var(--vc-prod-bg);
    color: var(--vc-prod-ink);
    font: var(--st-type-caption);
    font-weight: var(--st-weight-semibold);
  }
  .sec {
    margin: var(--st-space-8) var(--st-space-4) 0;
    padding-top: var(--st-space-8);
    border-top: 1px solid var(--st-chrome-separator);
  }
  .sec h3 {
    display: flex;
    gap: 6px;
    margin: 0 0 6px;
    font: var(--st-type-label);
    color: var(--st-text-secondary);
  }
  .sec h3 .r {
    margin-left: auto;
  }
  .vars {
    width: 100%;
    border-collapse: collapse;
    font: var(--st-type-caption);
  }
  .vars th,
  .vars td {
    height: 26px;
    padding: 0 4px;
    text-align: left;
    font-weight: normal;
  }
  .vars th,
  .vars .v {
    font-family: var(--st-font-mono);
  }
  .vars .v {
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--st-text-secondary);
  }
  .vars .v > :global(.st-icon) {
    width: 10px;
    height: 10px;
    margin-right: 4px;
    vertical-align: -1px;
  }
  .vars .from {
    text-align: right;
    white-space: nowrap;
    color: var(--st-text-secondary);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 10px;
    border-radius: var(--st-radius-capsule);
    background: var(--st-surface-wash);
    font: var(--st-type-label);
  }
  .chip:has(button) {
    padding-right: 2px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin: var(--st-space-8) var(--st-space-4) 2px;
    padding-top: var(--st-space-8);
    border-top: 1px solid var(--st-chrome-separator);
  }
  .none-yet {
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: var(--st-space-16);
    text-align: center;
  }
  .none-yet p {
    margin: 0;
  }
  .none-yet .title {
    font: var(--st-type-title3);
  }
  .quiet,
  .none-yet .caption {
    margin: 0;
    padding: 6px 10px;
    color: var(--st-text-secondary);
    font: var(--st-type-caption);
  }
  .error {
    margin: 0 0 6px;
    color: var(--vc-fail);
    font: var(--st-type-caption);
  }
</style>
