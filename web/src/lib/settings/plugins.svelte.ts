import { ConnectError, type Client } from '@connectrpc/connect';
import { unlessMissing, type Maybe } from '#lib/api/maybe.ts';
import { fileChange } from '#lib/editor/port.ts';
import type { FileChange } from '#lib/editor/seams.ts';
import type {
  EngineService,
  PluginManifest,
  PluginPermissions,
} from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { preview, Staged, type Preview } from '#lib/writes/staged.svelte.ts';

/** What a plugin may reach: hosts, secret names and files, and whether a scorer plugin's
 * inputs pass `redact.rules` (D1401; `false` only when asked or granted). */
export type PluginReach = Readonly<{
  network: readonly string[];
  secrets: readonly string[];
  files: readonly string[];
  redacted: boolean;
}>;

/**
 * What a plugin's manifest says it is, the scorers a scorer plugin adds (D1395) and the response
 * formats a format plugin adds (D1427).
 */
export type PluginAbout = Readonly<{
  id: string;
  version: string;
  kind: string;
  scorers: readonly string[];
  formats: readonly string[];
}>;

/** How a scorer or format plugin's inputs that skip `redact.rules` are named, as `vc plugin add` does. */
export const notRedacted = 'inputs without redact.rules (redacted: false)';

/** One plugin of the config or the lock (D715): what it asks for, what the lock grants it. */
export type PluginRow = Readonly<{
  id: string;
  source: string;
  about?: PluginAbout;
  asks: PluginReach;
  granted: PluginReach;
  /** A camelCase word: `ready`, `notInstalled`, `notApproved`, `asksForMore`, … */
  state: string;
  detail: string;
}>;

/** A plugin add's preview (D714): what it fetched, and the changes with their digest. */
export type PluginOffer = Readonly<{
  about?: PluginAbout;
  asks: PluginReach;
  resolved: string;
  integrity: string;
  warnings: readonly string[];
  files: readonly FileChange[];
  digest: string;
}>;

/** What the Plugins page asks of the engine; each change is a preview, then a write. */
export interface PluginsPort {
  list(): Promise<Maybe<readonly PluginRow[]>>;
  offer(source: string): Promise<Maybe<PluginOffer>>;
  add(source: string, digest: string): Promise<Maybe<unknown>>;
  removal(id: string): Promise<Maybe<Preview>>;
  remove(id: string, digest: string): Promise<Maybe<unknown>>;
}

const missing = 'Plugins need a newer vc: update it to list and add them here.';

const none: PluginReach = { network: [], secrets: [], files: [], redacted: true };

function reach(found: PluginPermissions | undefined): PluginReach {
  if (!found) return none;
  const { network, secrets, files } = found;
  return { network, secrets, files, redacted: found.redacted ?? true };
}

function about(manifest: PluginManifest | undefined): { about?: PluginAbout } {
  if (!manifest) return {};
  const { id, version, kind, scorers, formats } = manifest;
  return { about: { id, version, kind, scorers, formats } };
}

type PluginsClient = Pick<
  Client<typeof EngineService>,
  'pluginList' | 'pluginAdd' | 'pluginRemove'
>;

/** The port over PluginList, PluginAdd and PluginRemove. */
export function pluginsPort(client: PluginsClient): PluginsPort {
  return {
    list: () =>
      unlessMissing(missing, async () =>
        (await client.pluginList({})).plugins.map((plugin) => ({
          id: plugin.id,
          source: plugin.source,
          ...about(plugin.manifest),
          asks: reach(plugin.manifest?.permissions),
          granted: reach(plugin.granted),
          state: plugin.state,
          detail: plugin.detail,
        })),
      ),
    offer: (source) =>
      unlessMissing(missing, async () => {
        const got = await client.pluginAdd({ source, write: false });
        const { resolved, integrity, warnings, digest } = got;
        const files = got.files.map(fileChange);
        const asks = reach(got.manifest?.permissions);
        return { ...about(got.manifest), asks, resolved, integrity, warnings, files, digest };
      }),
    add: (source, digest) =>
      unlessMissing(missing, () =>
        client.pluginAdd({ source, write: true, expectedDigest: digest }),
      ),
    removal: (id) =>
      unlessMissing(missing, async () => preview(await client.pluginRemove({ id, write: false }))),
    remove: (id, digest) =>
      unlessMissing(missing, () =>
        client.pluginRemove({ id, write: true, expectedDigest: digest }),
      ),
  };
}

/**
 * `2.1.0 · reporter`, `0.1.0 · scorer · scorers: toxicity` for a scorer plugin, or
 * `0.1.0 · format · formats: gemini-array` for a format plugin.
 */
export function aboutText(about: PluginAbout): string {
  const lists = [
    ['scorers', about.scorers],
    ['formats', about.formats],
  ] as const;
  const added = lists
    .filter(([, names]) => names.length > 0)
    .map(([what, names]) => `${what}: ${names.join(', ')}`);
  return [about.version, about.kind, ...added].join(' · ');
}

/** `found` as one tag per thing it reaches: `network api.example.com`, `secrets SHOP_TOKEN`,
 * and {@link notRedacted} for a scorer plugin whose inputs skip `redact.rules`. */
export function reachTags(found: PluginReach): string[] {
  const tags = (['network', 'secrets', 'files'] as const).flatMap((kind) =>
    found[kind].map((one) => `${kind} ${one}`),
  );
  return found.redacted ? tags : [...tags, notRedacted];
}

/**
 * The Plugins page (D714, D715): the plugins listed, one add previewed then written with its
 * digest, and one removal previewed then written with its own.
 */
export class Plugins {
  list: readonly PluginRow[] = $state.raw([]);
  loaded = $state(false);
  /** Why the engine has no plugin RPCs, when it has none. */
  missing: string | undefined = $state();
  error: string | undefined = $state();
  readonly adding = new Staged();
  offer: PluginOffer | undefined = $state.raw();
  readonly removing = new Staged();
  /** The plugin whose removal is open. */
  removal: string | undefined = $state();
  readonly #port: PluginsPort;

  constructor(port: PluginsPort) {
    this.#port = port;
  }

  async load(): Promise<void> {
    try {
      const got = await this.#port.list();
      if (got.available) this.list = got.value;
      else this.missing = got.reason;
      this.error = undefined;
    } catch (error) {
      this.error = ConnectError.from(error).rawMessage;
    } finally {
      this.loaded = true;
    }
  }

  /** Forgets the add's preview, as when the source is edited or the dialog closes. */
  resetAdd(): void {
    this.offer = undefined;
    this.adding.reset();
  }

  previewAdd(source: string): Promise<void> {
    this.offer = undefined;
    return this.adding.review(async () => {
      const got = await this.#port.offer(source);
      if (got.available) this.offer = got.value;
      return got;
    });
  }

  /** Adds the plugin the preview showed, with its digest, then lists the plugins again. */
  async add(source: string): Promise<boolean> {
    const wrote = await this.adding.write((digest) => this.#port.add(source, digest));
    if (wrote) await this.#done(() => (this.offer = undefined));
    return wrote;
  }

  /** Opens `id`'s removal and previews it. */
  previewRemove(id: string): Promise<void> {
    this.removal = id;
    this.removing.reset();
    return this.removing.review(() => this.#port.removal(id));
  }

  closeRemove(): void {
    this.removal = undefined;
    this.removing.reset();
  }

  async remove(): Promise<boolean> {
    const id = this.removal;
    if (id === undefined) return false;
    const wrote = await this.removing.write((digest) => this.#port.remove(id, digest));
    if (wrote) await this.#done(() => (this.removal = undefined));
    return wrote;
  }

  async #done(close: () => void): Promise<void> {
    close();
    await this.load();
  }
}
