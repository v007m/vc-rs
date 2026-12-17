<script lang="ts">
  import { scoreText, type CheckLine } from './types.ts';

  let { checks }: { checks: readonly CheckLine[] } = $props();
</script>

<ul class="checks" aria-label="Checks">
  {#each checks as check, i (i)}
    <li class:failed={!check.passed}>
      <span class="mark" aria-hidden="true">{check.passed ? '✓' : '✗'}</span>
      <div class="what">
        <code class="vc-mono">{check.label}</code>
        <span class="vc-sr">{check.passed ? ' held' : ' failed'}</span>
        {#if check.score}
          <span class="score vc-mono" data-verdict={check.score.verdict}>
            <span class="vc-sr">score</span>
            {scoreText(check.score)}<span class="vc-sr">, {check.score.verdict}</span>
          </span>
          {#if check.score.reason}<div class="value">{check.score.reason}</div>{/if}
        {/if}
        {#if !check.passed}
          <div class="value">expected <code class="vc-mono">{check.expected}</code></div>
          {#if check.actual !== undefined}
            <div class="value">actual <code class="vc-mono">{check.actual}</code></div>
          {/if}
        {/if}
        {#if check.location}<div class="loc vc-mono">{check.location}</div>{/if}
      </div>
    </li>
  {/each}
</ul>

<style>
  .checks {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  /* flat rows with hairline separators, never boxes on the card (D658) */
  li {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr);
    gap: 8px;
    padding: 8px 2px;
    border-bottom: 1px solid var(--st-chrome-separator);
  }
  li:last-child {
    border-bottom: 0;
  }
  .mark {
    color: var(--vc-pass);
    font-weight: 600;
  }
  .failed .mark {
    color: var(--vc-fail);
  }
  .what {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .value,
  .loc {
    margin-top: 3px;
    font-size: 12.5px;
    color: var(--st-text-secondary);
  }
  .value code {
    color: var(--st-text-primary);
  }
  .score {
    margin-left: 6px;
    padding: 0 6px;
    border-radius: 999px;
    font-size: 12px;
    color: var(--st-text-secondary);
    border: 1px solid var(--st-chrome-separator);
  }
  .score[data-verdict='pass'] {
    color: var(--vc-pass);
  }
  .score[data-verdict='fail'],
  .score[data-verdict='error'] {
    color: var(--vc-fail);
  }
</style>
