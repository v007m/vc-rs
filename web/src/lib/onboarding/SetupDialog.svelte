<script lang="ts">
  import Dialog from '#lib/ui/Dialog.svelte';
  import type { Toasts } from '#lib/ui/toasts.svelte.ts';
  import InitWizard from './InitWizard.svelte';
  import type { InitChoices, OnboardingPort } from './port.ts';
  import type { Reload } from './steps.ts';

  /**
   * Sets up a project when a save first needs one (D760): the Client works in any folder, and
   * only writing an api or test file asks for a `vibranium.config.yaml`. Once it is written the
   * save carries on.
   */
  let {
    port,
    project,
    toasts,
    initial,
    onclose,
    ondone,
  }: {
    port: OnboardingPort;
    project: Reload;
    toasts: Toasts;
    initial: Partial<InitChoices>;
    onclose: () => void;
    ondone: () => void;
  } = $props();
</script>

<Dialog title="Set up a project to save" {onclose}>
  <div class="setup">
    <p class="lead">
      Saving writes files, so this folder needs a <code>vibranium.config.yaml</code> first. The answers
      below come from your request; change any of them, or leave one empty for the default.
    </p>
    <InitWizard {port} {project} {toasts} {initial} {ondone} />
  </div>
</Dialog>

<style>
  .setup {
    display: grid;
    gap: 12px;
  }
  .lead {
    margin: 0;
    color: var(--st-text-secondary);
  }
</style>
