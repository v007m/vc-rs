<script lang="ts">
  import { engine } from '#lib/api/transport.ts';
  import ClientScreen from '#lib/client/ClientScreen.svelte';
  import { ClientLayout } from '#lib/client/layout.svelte.ts';
  import { enginePort } from '#lib/client/port.ts';
  import { profiled } from '#lib/client/profiled.ts';
  import { engineSeams } from '#lib/client/seams.ts';
  import { ClientSession } from '#lib/client/session.svelte.ts';
  import { onboardingPort } from '#lib/onboarding/port.ts';
  import { TabStore, workspaceOf } from '#lib/client/tabs.ts';
  import { shellPort } from '#lib/scratchpad/shell.ts';
  import { AuthTest, authTestPort } from '#lib/settings/authTest.svelte.ts';
  import { getProjectStatus } from '#lib/shell/project.svelte.ts';
  import { page } from '$app/state';

  const project = getProjectStatus();
  // Every send and explain goes under the env pill's profiles, read at send time (D1699).
  const sent = profiled(engine, () => project.active);
  const port = enginePort(sent);
  const seams = engineSeams(sent);
  const client = new ClientSession(port, seams);
  const layout = new ClientLayout();
  const workspace = { project, port: shellPort(engine) };
  // The project's facts arrive with the shell; keep the tabs once they say which workspace this is.
  const tabs = $derived(
    project.name || project.scratchpad
      ? new TabStore(globalThis.localStorage, workspaceOf(project))
      : undefined,
  );
  const auth = new AuthTest(authTestPort(engine));
  // Save to project… lands here as ?import=scratchpad&only=<fileId> (D1690).
  const importing =
    page.url.searchParams.get('import') === 'scratchpad'
      ? (page.url.searchParams.get('only') ?? '')
      : undefined;
  void client.load();
</script>

<svelte:head><title>API client · Vibranium</title></svelte:head>

<ClientScreen
  {client}
  {port}
  {layout}
  history={seams}
  {project}
  setup={onboardingPort(engine)}
  {workspace}
  {tabs}
  {auth}
  {importing}
/>
