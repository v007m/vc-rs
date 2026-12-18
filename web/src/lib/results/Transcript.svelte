<script lang="ts">
  import Icon from '#lib/shell/Icon.svelte';
  import {
    durationText,
    stopClass,
    turnChips,
    turnsLine,
    usdText,
    type Conversation,
  } from './transcript.ts';

  /**
   * A looped call's conversation (D1368, D1384): its loop line with the stop chip, the opening,
   * each model turn with its time, token and cost chips, and each tool call with its arguments
   * and result folded away. Every text is masked by the run.
   */
  let { conversation }: { conversation: Conversation } = $props();
  const uid = $props.id();
  const spent = $derived(
    [
      durationText(conversation.ms),
      conversation.cost === undefined ? '' : usdText(conversation.cost),
    ]
      .filter(Boolean)
      .join(' · '),
  );
</script>

<section class="transcript" aria-labelledby="{uid}-h">
  <header>
    <h4 class="vc-mono" id="{uid}-h">{conversation.action}</h4>
    <span class="st-secondary">{turnsLine(conversation)}</span>
    <span class="st-badge {stopClass[conversation.stopped] ?? ''}">{conversation.stopped}</span>
    <span class="st-secondary">{spent}</span>
  </header>
  <ol>
    {#if conversation.opening}
      <li class="said user">
        <span class="who">user</span>
        <p>{conversation.opening}</p>
      </li>
    {/if}
    {#each conversation.turns as turn, i (i)}
      <li class="said assistant">
        <span class="who">assistant {i + 1}</span>
        {#if turn.text}<p>{turn.text}</p>{/if}
        <span class="chips">
          {#each turnChips(turn) as chip (chip)}<span class="st-badge">{chip}</span>{/each}
        </span>
      </li>
      {#each turn.tools as tool, t (t)}
        <li class="tool" class:failed={tool.error !== undefined}>
          <details>
            <summary>
              <Icon name="chevron" class="vc-chev" />
              <span class="vc-mono">{tool.name}</span>
              <span class="st-secondary">
                {tool.error === undefined ? '← result' : `✕ ${tool.error}`} · {tool.kind ??
                  'no entry'}
              </span>
            </summary>
            <div class="label">Arguments</div>
            <pre class="vc-mono">{tool.args}</pre>
            {#if tool.result !== undefined}
              <div class="label">Result</div>
              <pre class="vc-mono">{tool.result}</pre>
            {/if}
          </details>
        </li>
      {/each}
      {#if turn.user}
        <li class="said user">
          <span class="who">user</span>
          <p>{turn.user}</p>
        </li>
      {/if}
    {/each}
  </ol>
</section>

<style>
  .transcript {
    display: grid;
    gap: 8px;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
  }
  h4 {
    margin: 0;
    font-size: 13px;
  }
  ol {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .said {
    display: grid;
    gap: 4px;
    max-width: 85%;
    padding: 8px 12px;
    border-radius: var(--vc-radius-inner);
  }
  .user {
    justify-self: end;
    background: var(--st-accent-soft);
  }
  .assistant {
    justify-self: start;
    background: var(--st-surface-wash);
  }
  .who,
  .label {
    font-size: 12px;
    color: var(--st-text-secondary);
  }
  .label {
    margin: 8px 0 4px;
  }
  p {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tool {
    margin-left: 16px;
    padding: 6px 12px;
    border-left: 2px solid var(--st-chrome-separator);
  }
  .tool.failed {
    border-left-color: var(--vc-fail-ink);
  }
  summary {
    cursor: pointer;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    overflow-wrap: anywhere;
  }
  pre {
    margin: 0;
    padding: 10px;
    max-height: 360px;
    overflow: auto;
    border-radius: var(--vc-radius-inner);
    background: var(--st-surface-input-on-card);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .st-secondary {
    color: var(--st-text-secondary);
  }
</style>
