<script lang="ts">
  import { Verdict, type Approval } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
  import Icon from '#lib/shell/Icon.svelte';
  import { ago, type AgentDesk } from './desk.svelte.ts';

  let { desk, now }: { desk: AgentDesk; now: number } = $props();

  /** The approval whose "Always allow" is asking for confirmation. */
  let confirming: bigint | undefined = $state();

  function decide(approval: Approval, verdict: Verdict): void {
    confirming = undefined;
    void desk.decide(approval.id, verdict);
  }
</script>

<section class="queue" aria-labelledby="queue-h">
  <h2 id="queue-h" class="st-title3">Waiting for you</h2>
  <p class="lead">
    The agent is paused until you decide. With no browser open, decide with <code
      >vc approve &lt;id&gt;</code
    > in another terminal.
  </p>
  {#each desk.pending as approval (approval.id)}
    {@const busy = desk.deciding === approval.id}
    <article class="ask-item" aria-labelledby="ask-{approval.id}">
      <h3 id="ask-{approval.id}" class="ask">
        <strong>{approval.agent}</strong> wants to <span class="vc-mono">{approval.tool}</span> on
        <span class="st-badge vc-accent">{approval.profile}</span>
      </h3>
      <p class="meta">
        {#each approval.effects as effect (effect)}<span class="st-badge vc-mono">{effect}</span
          >{/each}
        <span>Asked {ago(approval.createdMs, now)}</span>
      </p>
      <p>{approval.summary}</p>
      <details>
        <summary class="vc-disclosure"><Icon name="chevron" class="vc-chev" />Arguments</summary>
        <pre class="vc-mono">{approval.arguments}</pre>
      </details>
      {#if confirming === approval.id}
        <div class="confirm" role="group" aria-label="Confirm always allow">
          {#if approval.effects.length > 0}
            <p>
              Always allow keeps a rule in <code>.vibranium/history.db</code> on this machine, never
              in the YAML, so later <span class="vc-mono">{approval.tool}</span> calls on
              {approval.profile} that only {approval.effects.join(' or ')} run without asking, whatever
              protocol they use. A write, or a run that reaches a <code>command:</code> or
              <code>script:</code> action, still asks.
            </p>
          {:else}
            <p>
              No rule can cover this: a write, or a run that reaches a <code>command:</code> or
              <code>script:</code> action, asks every time. Always allow approves it once.
            </p>
          {/if}
          <button
            class="st-btn st-btn--primary st-btn--sm"
            type="button"
            disabled={busy}
            onclick={() => decide(approval, Verdict.ALWAYS_ALLOW)}
          >
            {approval.effects.length > 0 ? 'Save rule and approve' : 'Approve this once'}
          </button>
          <button class="st-btn st-btn--sm" type="button" onclick={() => (confirming = undefined)}
            >Cancel</button
          >
        </div>
      {:else}
        <div class="actions">
          <button
            class="st-btn st-btn--primary st-btn--sm"
            type="button"
            disabled={busy}
            onclick={() => decide(approval, Verdict.APPROVE)}
          >
            Approve once
          </button>
          <button
            class="st-btn st-btn--sm"
            type="button"
            disabled={busy}
            onclick={() => (confirming = approval.id)}
          >
            Always allow on {approval.profile}
          </button>
          <button
            class="st-btn st-btn--sm"
            type="button"
            disabled={busy}
            onclick={() => decide(approval, Verdict.DENY)}
          >
            Deny
          </button>
        </div>
      {/if}
    </article>
  {:else}
    <div class="empty">
      <p><strong>Nothing waiting.</strong></p>
      <p>Agents pause here when they need you. Your decisions are in the activity log below.</p>
    </div>
  {/each}
</section>

<style>
  .queue {
    display: grid;
    gap: 12px;
  }
  .lead,
  .meta,
  .empty p {
    margin: 0;
    color: var(--st-text-secondary);
  }
  /* one request per row of the screen's card, never a card in the card (D590): rows split by a rule */
  .ask-item {
    display: grid;
    gap: 8px;
    padding-block: 16px;
  }
  .ask-item + .ask-item {
    border-top: 1px solid var(--st-chrome-separator);
  }
  .ask-item p {
    margin: 0;
  }
  .ask {
    margin: 0;
    font: var(--st-type-callout);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  pre {
    margin: 8px 0 0;
    padding: 12px;
    border-radius: var(--vc-radius-inner);
    background: var(--st-surface-wash);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .actions,
  .confirm {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .confirm p {
    flex-basis: 100%;
  }
</style>
