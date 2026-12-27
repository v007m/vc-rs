<script lang="ts">
  import { urlParts } from './wire.ts';

  /**
   * The request bar's URL (§3.4): `${…}` templates are tinted by a mirror drawn behind the
   * transparent text of the input, which keeps the caret, selection and native editing.
   */
  let {
    value = $bindable(),
    id,
    label,
    readonly = false,
    placeholder = '',
  }: {
    value: string;
    id: string;
    label: string;
    readonly?: boolean;
    placeholder?: string;
  } = $props();

  let input: HTMLInputElement | undefined = $state();
  let scroll = $state(0);
  const parts = $derived(urlParts(value));
</script>

<div class="url-field">
  <div class="mirror" aria-hidden="true" style:translate="{-scroll}px 0">
    {#each parts as part, at (at)}{#if part.name !== undefined}<span class="tok">{part.text}</span
        >{:else}{part.text}{/if}{/each}
  </div>
  <label class="vc-sr" for={id}>{label}</label>
  <input
    {id}
    autocomplete="off"
    spellcheck="false"
    {readonly}
    {placeholder}
    bind:value
    bind:this={input}
    onscroll={() => (scroll = input?.scrollLeft ?? 0)}
    oninput={() => (scroll = input?.scrollLeft ?? 0)}
  />
</div>

<style>
  .url-field {
    position: relative;
    flex: 1 1 auto;
    align-self: stretch;
    min-width: 0;
    overflow: hidden;
  }
  /* the .url capsule around this sets the padding and the mono face; both layers inherit them */
  .mirror,
  .url-field input {
    padding: 0;
    font: inherit;
    letter-spacing: inherit;
    white-space: pre;
  }
  .mirror {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    color: var(--st-text-primary);
    pointer-events: none;
  }
  .tok {
    color: var(--st-accent);
  }
  .url-field input {
    position: relative;
    width: 100%;
    height: 100%;
    border: 0;
    background: transparent;
    color: transparent;
    caret-color: var(--st-text-primary);
  }
  .url-field input::placeholder {
    color: var(--st-text-tertiary);
  }
  .url-field input::selection {
    background: color-mix(in srgb, var(--st-accent) 24%, transparent);
    color: var(--st-text-primary);
  }
  .url-field input:focus-visible {
    outline: none;
  }
</style>
