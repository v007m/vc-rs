<script lang="ts">
  import { cut, scoreText, type CheckLine } from './types.ts';

  let { checks }: { checks: readonly CheckLine[] } = $props();
</script>

<ul class="checks" aria-label="Checks">
  {#each checks as check, i (i)}
    {@const unknown = check.score?.verdict === 'unknown'}
    <li class:failed={!check.passed} class:unknown>
      <span class="mark" aria-hidden="true">{unknown ? '?' : check.passed ? '✓' : '✗'}</span>
      <div class="what">
        <code class="vc-mono">{check.label}</code>
        <span class="vc-sr">{check.passed ? ' held' : ' failed'}</span>
        {#if check.score}
          <span class="score vc-mono" data-verdict={check.score.verdict}>
            <span class="vc-sr">score</span>
            {scoreText(check.score)}<span class="vc-sr">, {check.score.verdict}</span>
          </span>
          {#if check.score.reason}<div class="value">{cut(check.score.reason)}</div>{/if}
          {#if check.score.plugin}
            {@const plugin = check.score.plugin}
            <div class="value judge vc-mono">
              {[
                `plugin ${plugin.id}${plugin.version ? `@${plugin.version}` : ''}`,
                plugin.categories.join(', '),
                plugin.verdict && `said ${plugin.verdict}`,
              ]
                .filter(Boolean)
                .join(' · ')}
            </div>
          {/if}
          {#if check.score.model}
            {@const model = check.score.model}
            <div class="value judge vc-mono">
              {[model.api, model.model, model.rubric, model.rubricHash].filter(Boolean).join(' · ')}
            </div>
            {#if model.samples.length > 1}
              <ol class="value samples" aria-label="Samples">
                {#each model.samples as sample, n (n)}
                  <li>
                    <b>{sample.verdict || 'undecided'}</b>{sample.critique
                      ? `: ${sample.critique}`
                      : ''}
                  </li>
                {/each}
              </ol>
            {/if}
          {/if}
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
  .score[data-verdict='unknown'],
  .unknown .mark {
    color: var(--vc-warn);
  }
  .samples {
    margin: 3px 0 0;
    padding-left: 18px;
  }
  .samples li {
    display: list-item;
    padding: 0;
    border: 0;
  }
</style>
