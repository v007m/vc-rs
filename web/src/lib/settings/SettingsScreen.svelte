<script lang="ts">
  import { resolve } from '$app/paths';
  import Caption from '#lib/ui/Caption.svelte';
  import AuthSection from './AuthSection.svelte';
  import type { AuthTest } from './authTest.svelte.ts';
  import ConfigFormSection from './ConfigForm.svelte';
  import type { ConfigForm } from './configForm.svelte.ts';
  import { MASKED } from './port.ts';
  import type { SecretCheck } from './secretCheck.svelte.ts';
  import SecretsSection from './SecretsSection.svelte';
  import type { SecretSchema } from './secrets.svelte.ts';
  import type { EffectiveSettings } from './settings.svelte.ts';

  let {
    settings,
    form,
    schema,
    check,
    auth,
  }: {
    settings: EffectiveSettings;
    form?: ConfigForm;
    schema?: SecretSchema;
    check?: SecretCheck;
    auth?: AuthTest;
  } = $props();
  const uid = $props.id();
  const editorHref = `${resolve('/tests/editor')}?file=vibranium.config.yaml`;
  const maskedNote = ' (secret, masked)';
</script>

{#snippet shown(value: string)}
  {#if value === MASKED}
    <span class="masked">{MASKED}<span class="vc-sr">{maskedNote}</span></span>
  {:else}
    {value}
  {/if}
{/snippet}

<div class="settings">
  <p class="intro">
    Where each setting's value comes from under the profile you pick, as
    <code>vc config explain</code> shows it. Change them{form ? ' below or' : ''} in
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- editorHref is resolve('/tests/editor') plus a query -->
    <a href={editorHref} aria-label="Open vibranium.config.yaml in the editor"
      ><code>vibranium.config.yaml</code></a
    >; secrets are declared in <code>.env.schema</code>{schema ? ', below,' : ''} and always show masked.
  </p>
  <label class="profile">
    Profile
    <select
      class="st-input"
      value={settings.profile}
      disabled={settings.profiles.length === 0}
      aria-describedby="{uid}-settings-profile-c"
      onchange={(e) => void settings.choose(e.currentTarget.value)}
    >
      {#each settings.profiles as profile (profile)}
        <option value={profile}>{profile}</option>
      {/each}
    </select>
  </label>
  <Caption
    id="{uid}-settings-profile-c"
    text="The profile this page explains and tests auth under. Runs keep the profile the Env pill shows."
  />
  {#if settings.error}
    <p class="error" role="alert">{settings.error}</p>
  {/if}
  {#each settings.notices as notice, i (i)}
    <p class="notice">{notice}</p>
  {/each}
  <table class="vc-table" aria-busy={settings.loading}>
    <caption class="st-title3">Effective settings</caption>
    <thead>
      <tr><th scope="col">Key</th><th scope="col">Value</th><th scope="col">Set by</th></tr>
    </thead>
    <tbody>
      {#each settings.values as { key, layers } (key)}
        {@const [winner, ...replaced] = layers}
        <tr>
          <th scope="row" class="vc-mono">{key}</th>
          <td class="vc-mono"
            >{#if winner}{@render shown(winner.value)}{/if}</td
          >
          <td>
            {winner?.source ?? '—'}
            {#if replaced.length > 0}
              <ul class="over">
                {#each replaced as layer, i (i)}
                  <li>
                    over <span class="vc-mono">{@render shown(layer.value)}</span> ({layer.source})
                  </li>
                {/each}
              </ul>
            {/if}
          </td>
        </tr>
      {:else}
        <tr
          ><td colspan="3" class="empty">{settings.loading ? 'Loading…' : 'Nothing to show.'}</td
          ></tr
        >
      {/each}
    </tbody>
  </table>
  {#if form}<ConfigFormSection {form} />{/if}
  {#if schema}<SecretsSection {schema} {check} profiles={settings.profiles} />{/if}
  {#if auth}<AuthSection {auth} profile={settings.profile} />{/if}
</div>

<style>
  .settings {
    display: grid;
    gap: 12px;
    max-width: 960px;
  }
  .intro {
    margin: 0;
    color: var(--st-text-secondary);
  }
  .profile {
    display: flex;
    gap: 8px;
    align-items: center;
    color: var(--st-text-secondary);
  }
  .profile select {
    flex: 0 1 240px;
    min-width: 0;
  }
  caption {
    text-align: left;
    margin-bottom: 8px;
  }
  /* the shared table recipe (D669), cells to the top for multi-line values */
  .vc-table th,
  .vc-table td {
    vertical-align: top;
  }
  .over {
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
    color: var(--st-text-secondary);
  }
  .masked {
    letter-spacing: 1px;
  }
  .empty,
  .notice {
    color: var(--st-text-secondary);
  }
  .error {
    color: var(--vc-fail);
  }
</style>
