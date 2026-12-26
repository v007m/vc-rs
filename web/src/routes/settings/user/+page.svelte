<script lang="ts">
  import { engine } from '#lib/api/transport.ts';
  import Screen from '#lib/Screen.svelte';
  import { ScratchSecrets, scratchSecretsPort } from '#lib/settings/scratchSecrets.svelte.ts';
  import ScratchSecretsSection from '#lib/settings/ScratchSecretsSection.svelte';
  import { UserSettings, userSettingsPort } from '#lib/settings/userSettings.svelte.ts';
  import UserSettingsScreen from '#lib/settings/UserSettingsScreen.svelte';
  import { getProjectStatus } from '#lib/shell/project.svelte.ts';
  import { untrack } from 'svelte';

  const settings = new UserSettings(userSettingsPort(engine));
  void settings.load();
  const project = getProjectStatus();
  // Only the Scratch Pad keeps secrets in the keychain by name (D1704); a project uses .env.schema.
  const secrets = new ScratchSecrets(scratchSecretsPort(engine));
  $effect(() => {
    if (project.scratchpad) untrack(() => void secrets.load());
  });
</script>

<Screen title="Your settings">
  <UserSettingsScreen {settings} />
  {#if project.scratchpad}<ScratchSecretsSection {secrets} />{/if}
</Screen>
