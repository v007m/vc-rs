<script lang="ts">
  import { engine } from '#lib/api/transport.ts';
  import ClientScreen from '#lib/client/ClientScreen.svelte';
  import { ClientLayout } from '#lib/client/layout.svelte.ts';
  import { enginePort } from '#lib/client/port.ts';
  import { KeptByWorkspace, authConfigPort } from '#lib/client/newAuth.svelte.ts';
  import { profiled } from '#lib/client/profiled.ts';
  import { keychainSink, schemaSink, sinkFor } from '#lib/client/secretSink.ts';
  import { engineSeams } from '#lib/client/seams.ts';
  import { ClientSession } from '#lib/client/session.svelte.ts';
  import { onboardingPort } from '#lib/onboarding/port.ts';
  import { TabStore, workspaceOf } from '#lib/client/tabs.ts';
  import { shellPort } from '#lib/scratchpad/shell.ts';
  import { AuthTest, authTestPort } from '#lib/settings/authTest.svelte.ts';
  import { scratchSecretsPort } from '#lib/settings/scratchSecrets.svelte.ts';
  import { schemaPort } from '#lib/settings/secrets.svelte.ts';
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
  // A locked header or a New auth… secret: the keychain in the Scratch Pad, else .env.schema
  // (D1726); neither until the shell says which this workspace is (D1847).
  const sinks = {
    values: keychainSink(scratchSecretsPort(engine)),
    names: schemaSink(schemaPort(engine)),
  };
  const config = authConfigPort(engine);
  // What New auth… kept without writing its auth outlives the form, per workspace (D1852).
  const kept = new KeptByWorkspace();
  const secrets = $derived.by(() => {
    const sink = sinkFor(project, sinks);
    return sink && { sink, config, kept: kept.of(workspaceOf(project)) };
  });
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
  {secrets}
  {importing}
/>
