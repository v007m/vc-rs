<script lang="ts">
  import CheckList from '#lib/results/CheckList.svelte';
  import Waterfall from '#lib/results/Waterfall.svelte';
  import EmptyState from '#lib/ui/EmptyState.svelte';
  import Icon from '#lib/shell/Icon.svelte';
  import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
  import Tabs from '#lib/ui/Tabs.svelte';
  import { getToasts, type Toasts } from '#lib/ui/toasts.svelte.ts';
  import type { AddedCheck } from './apiForm.ts';
  import { bodyFile, download } from './bar.ts';
  import BodyView from './BodyView.svelte';
  import type { CallOutput } from './port.ts';
  import { headline, parseResponse } from './response.ts';
  import { cookies, size, statusClass } from './wire.ts';

  /**
   * The response card (D560, D1692, D1695): a status line with ⋯ (Copy body, Save body to
   * file…), then Body, Headers, Cookies (read from Set-Cookie; there is no jar, D1689),
   * Timeline (timing, then vc's own text) and, when the call had any, Checks with the values
   * saved. A body value can add a check (D562).
   */
  let {
    output,
    sending = false,
    oncheck,
    toasts = getToasts(),
  }: {
    output: CallOutput | undefined;
    sending?: boolean;
    oncheck?: (check: AddedCheck) => string | undefined;
    toasts?: Toasts;
  } = $props();

  let tab = $state('body');
  const response = $derived(parseResponse(output?.responseJson));
  const timing = $derived(output?.exchange?.timing);
  const jar = $derived(response ? cookies(response.headers) : []);
  const failed = $derived(output?.checks.filter((c) => !c.passed).length ?? 0);
  const checked = $derived((output?.checks.length ?? 0) + (output?.saved.length ?? 0) > 0);
  const tabs = $derived([
    { id: 'body', label: 'Body' },
    { id: 'headers', label: 'Headers', ...count(response?.headers.length) },
    { id: 'cookies', label: 'Cookies', ...count(jar.length) },
    { id: 'timeline', label: 'Timeline' },
    ...(checked ? [{ id: 'checks', label: 'Checks', ...checkCount() }] : []),
  ]);
  /** The tabs that show what the call itself reported, with or without a response. */
  const reported = new Set(['checks', 'timeline']);
  const more: readonly MenuItem[] = $derived([
    { id: 'copy', label: 'Copy body', disabled: !response },
    { id: 'file', label: 'Save body to file…', disabled: !response },
  ]);

  function count(n: number | undefined): { count?: string } {
    return n ? { count: String(n) } : {};
  }

  /** ⋯: copies the body, or hands it to the browser as a file. */
  async function pick(id: string): Promise<void> {
    const file = bodyFile(output);
    if (!file) return;
    if (id === 'file') {
      download(file);
      return;
    }
    try {
      await navigator.clipboard.writeText(file.text);
      toasts.show('Copied the response body.');
    } catch {
      toasts.show('The browser did not allow copying.', 'error');
    }
  }

  function checkCount(): { count?: string; bad?: boolean } {
    const all = output?.checks.length ?? 0;
    return all ? { count: `${all - failed}/${all}`, bad: failed > 0 } : {};
  }

  /** The headline after its status code, which the chip shows: `Created · 9 ms · …`. */
  function rest(text: string, status: number | undefined): string {
    const line = headline(text);
    return status !== undefined && line.startsWith(`${status} `)
      ? line.slice(String(status).length + 1)
      : line;
  }
</script>

<section class="st-card st-card--glass" aria-label="Response">
  {#if !output}
    <div class="resp-empty vc-grow">
      <EmptyState
        icon="send"
        title={sending ? 'Sending…' : 'Send the request to see the response'}
        caption={sending ? undefined : '⌘↵'}
      />
    </div>
  {:else}
    <div class="card-head">
      <p class="resp-meta vc-grow">
        {#if response}<span class="hs" data-class={statusClass(response.status)}
            >{response.status}</span
          >{/if}
        <span>{rest(output.text, response?.status)}</span>
        {#if output.wire}
          <span><b>{size(output.wire.size)}</b></span>
          {#if output.wire.protocol}<span class="vc-mono">{output.wire.protocol}</span>{/if}
        {/if}
        {#if output.checks.length}
          <span class="checks" class:is-fail={failed > 0}
            >{failed ? `${failed} failed` : 'checks pass'}</span
          >
        {/if}
      </p>
      <Menu
        label="More response actions"
        items={more}
        button="st-icon-btn"
        onpick={(id) => void pick(id)}><Icon name="dots" /></Menu
      >
    </div>
    <Tabs
      label="Response"
      {tabs}
      bind:selected={() => (tabs.some((t) => t.id === tab) ? tab : 'body'), (id) => (tab = id)}
    >
      {#snippet panel(id)}
        {#if !response && !reported.has(id)}
          <p class="st-secondary">No response came back; the Timeline tab says why.</p>
        {:else if id === 'body' && response}
          <BodyView {response} {oncheck} />
        {:else if id === 'headers' && response}
          {@render pairs('Response headers', ['Header', 'Value'], response.headers)}
        {:else if id === 'cookies'}
          {#if jar.length}
            {@render pairs(
              'Cookies',
              ['Cookie', 'Value', 'Domain', 'Path', 'Expires', 'Flags'],
              jar.map((c) => [c.name, c.value, c.domain, c.path, c.expires, c.flags]),
            )}
          {:else}
            <p class="st-secondary">The response set no cookies.</p>
          {/if}
          <p class="st-secondary">
            Vibranium keeps no cookie jar; add a Cookie header or a var to send one.
          </p>
        {:else if id === 'timeline'}
          {#if timing}<Waterfall {timing} />{/if}
          <pre class="out vc-mono" aria-label="vc output">{output.text}</pre>
          {#each output.notices as notice, i (i)}
            <p class="st-secondary">{notice}</p>
          {/each}
        {:else}
          {#if output.checks.length}
            <CheckList checks={output.checks} />
          {:else}
            <p class="st-secondary">No checks ran.</p>
          {/if}
          {#if output.saved.length}
            {@render pairs(
              'Saved values',
              ['Name', 'From', 'Value'],
              output.saved.map((s) => [s.name, s.from, s.value]),
            )}
          {/if}
        {/if}
      {/snippet}
    </Tabs>
  {/if}
</section>

{#snippet pairs(label: string, head: readonly string[], rows: readonly (readonly string[])[])}
  <table class="client-table" aria-label={label}>
    <thead>
      <tr>
        {#each head as name (name)}<th scope="col">{name}</th>{/each}
      </tr>
    </thead>
    <tbody>
      {#each rows as [first, ...more], i (i)}
        <tr>
          <th scope="row" class="vc-mono">{first}</th>
          {#each more as cell, j (j)}<td class="vc-mono">{cell}</td>{/each}
        </tr>
      {/each}
    </tbody>
  </table>
{/snippet}

<style>
  /* a status word in the text line, not a badge: badges never sit in a control row (D611) */
  .checks {
    color: var(--vc-pass-ink);
    font-weight: var(--st-weight-medium);
  }
  .checks.is-fail {
    color: var(--vc-fail-ink);
  }
  .out {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
