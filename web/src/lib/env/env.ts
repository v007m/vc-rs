import { clientKey, type KeyEventLike } from '#lib/client/keys.ts';
import { isApple } from '#lib/shell/keys.ts';
import { MASKED, type ConfigValue } from '#lib/settings/port.ts';

/**
 * The environment picker's reading of `ExplainConfig` (docs/design/projectless-client.md §3.6,
 * D1699): the vars under the active profiles, each with the layer that won, and the Globals the
 * user config adds under every project. Values come masked from the engine; none is unmasked.
 */

/** Where `ExplainConfig` says a user config value comes from. */
export const USER_CONFIG = 'the user config';

/** One active var: its winning value, masked when it is a secret, and the layer it came from. */
export type EnvVar = Readonly<{ name: string; value: string; from: string; secret: boolean }>;

/** The profiles whose ID holds `query`, case ignored, in the config's order. */
export function matching(profiles: readonly string[], query: string): string[] {
  const wanted = query.trim().toLowerCase();
  return profiles.filter((profile) => profile.toLowerCase().includes(wanted));
}

/** Whether `profile` reads as live data (D504): `prod`, or a word that starts with it. */
export function isLive(profile: string | undefined): boolean {
  return profile !== undefined && /^prod/i.test(profile);
}

/** The picker's short name for a layer: Globals for the user config, a profile by its ID. */
export function layerName(source: string): string {
  if (source === USER_CONFIG) return 'Globals';
  const profile = /(?:^|, )profile (\S+)$/.exec(source)?.[1];
  if (profile !== undefined) return profile;
  return source === 'vibranium.config.yaml' ? 'config' : source;
}

/** The vars `values` holds, each with the layer that won; settings other than vars are left out. */
export function activeVars(values: readonly ConfigValue[]): EnvVar[] {
  return values.flatMap(({ key, layers }) => {
    const winner = layers[0];
    if (!key.startsWith('vars.') || !winner) return [];
    const { value, source } = winner;
    return [{ name: key.slice(5), value, from: layerName(source), secret: value.includes(MASKED) }];
  });
}

/** How many vars the user config sets, whether or not a closer layer wins over them. */
export function globalsCount(values: readonly ConfigValue[]): number {
  return values.filter(
    ({ key, layers }) =>
      key.startsWith('vars.') && layers.some(({ source }) => source === USER_CONFIG),
  ).length;
}

/** The pill's words for the active profiles, in order: `dev + euWest`. */
export function activeLabel(active: readonly string[]): string {
  return active.length > 0 ? active.join(' + ') : '—';
}

/** Whether `event` is ⌘E (Ctrl+E off Apple), which opens the picker in a browser and the desktop. */
export function isEnvKey(event: KeyEventLike, apple = isApple()): boolean {
  return clientKey(event, 'browser', apple)?.action === 'env';
}
