import { declare, parseSchema } from '#lib/settings/envSchema.ts';
import { MASKED } from '#lib/settings/port.ts';
import type { ScratchSecretsPort } from '#lib/settings/scratchSecrets.svelte.ts';
import type { SchemaPort } from '#lib/settings/secrets.svelte.ts';

/** A secret the Client takes out of a request or an auth: its name, and the value typed. */
export type Secret = Readonly<{ name: string; value: string }>;

/** `values` where a secret's value is stored, `names` where only its name is declared. */
export type SecretHolds = 'values' | 'names';

/**
 * Where the Client puts a secret it locks (D1726, D1842): in the Scratch Pad the value goes to
 * the OS keychain through SetSecret (D1688); in a project only the name is declared in
 * `.env.schema`, the value staying in `.env` or the secrets provider (D247). Either way the
 * file then reads it as `${secret.NAME}`.
 */
export interface SecretSink {
  readonly holds: SecretHolds;
  /**
   * The names in use: in the Scratch Pad those whose value is stored (a declared name with no
   * value, expired or never set, is not, and may be given one, D1859); in a project those
   * `.env.schema` declares.
   */
  names(): Promise<readonly string[]>;
  /**
   * Keeps each secret; gives back what was done, in words that name no value. `kept` hears each
   * name as it is kept, so a failure part way says which ones were.
   */
  keep(secrets: readonly Secret[], kept?: (name: string) => void): Promise<string>;
  /**
   * Takes back what `keep` did for `names` when the write it was for failed, where leaving it
   * would do harm: a project's declaration with no value fails every run (V5114, D1857). A
   * stored value stays, to be used again. In a project the names are taken out only while
   * `.env.schema` is as the keep left it; otherwise this fails with `StillDeclared` (D1864).
   */
  release(names: readonly string[]): Promise<void>;
}

/** The longest secret name the engine takes (`scratchpad_secrets::NAME_LIMIT`). */
export const NAME_LIMIT = 128;
const SECRET_NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;
/** A value that is one secret reference and nothing else, `${secret.NAME}`. */
export const SECRET_ONLY = /^\$\{\s*secret\.[A-Za-z_][A-Za-z0-9_]*\s*\}$/;

/** How a file reads the secret `name`. */
export function secretRef(name: string): string {
  return `\${secret.${name}}`;
}

/** `text` as a secret name in upper snake case: `x-api-key` is `X_API_KEY`, `clientSecret` `CLIENT_SECRET`. */
export function upperSnake(text: string): string {
  const words = text
    .replace(/([a-z0-9])([A-Z])/g, '$1_$2')
    .split(/[^A-Za-z0-9]+/)
    .filter((word) => word !== '');
  const name = words.join('_').toUpperCase();
  return /^[0-9]/.test(name) ? `_${name}` : name;
}

/**
 * Why `name` cannot name a new secret, or undefined when it can. Where values are stored, a
 * name in use is refused, so no value is replaced unseen (D1843).
 */
export function secretNameProblem(
  name: string,
  taken: readonly string[],
  holds: SecretHolds,
): string | undefined {
  if (!SECRET_NAME.test(name) || name.length > NAME_LIMIT)
    return 'Use letters, digits and _, not starting with a digit: SHOP_TOKEN.';
  if (holds === 'values' && taken.includes(name))
    return `${name} is a Scratch Pad secret already: pick another name, or replace its value in Your settings.`;
  return undefined;
}

/** Whether the lock can take `value` out: text that is not masked and holds no `${…}`. */
export function lockable(value: string): boolean {
  return value.trim() !== '' && !value.includes(MASKED) && !value.includes('${');
}

function listed(names: readonly string[]): string {
  return names.join(', ');
}

/** The Scratch Pad's sink: each value to the keychain, which also declares its name. */
export function keychainSink(port: ScratchSecretsPort): SecretSink {
  return {
    holds: 'values',
    async names() {
      return (await port.list()).entries.filter(({ stored }) => stored).map(({ name }) => name);
    },
    async keep(secrets, kept) {
      for (const { name, value } of secrets) {
        await port.set(name, value);
        kept?.(name);
      }
      return `Stored ${listed(secrets.map(({ name }) => name))} in your OS keychain.`;
    },
    async release() {},
  };
}

/** Why a release took nothing back: `.env.schema` changed after the keep (D1864). */
export class StillDeclared extends Error {
  constructor(names: readonly string[]) {
    const one = names.length === 1;
    super(
      `${listed(names)} ${one ? 'stays' : 'stay'} declared in .env.schema; remove ${one ? 'it' : 'them'} in Settings › Secrets if nothing uses ${one ? 'it' : 'them'}.`,
    );
  }
}

/** `text` without the bare `NAME=` lines declaring `names`: what `declare` added, nothing else. */
function withdrawn(text: string, names: readonly string[]): string {
  const bare = names.map((name) => `${name}=`);
  return text
    .split('\n')
    .filter((line) => !bare.includes(line.trim()))
    .join('\n');
}

/**
 * A project's sink: each name `.env.schema` lacks is declared there by one guarded write, and
 * no value goes anywhere. With no `.env.schema` the project checks no names, so none is added.
 */
export function schemaSink(port: SchemaPort): SecretSink {
  let wrote: string | undefined;
  return {
    holds: 'names',
    async names() {
      return parseSchema((await port.read()).text).map(({ name }) => name);
    },
    async keep(secrets, kept) {
      const names = secrets.map(({ name }) => name);
      const where = `Set ${listed(names)} in .env or your secrets provider.`;
      const { text, digest } = await port.read();
      const declared = new Set(parseSchema(text).map(({ name }) => name));
      const fresh = digest === undefined ? [] : names.filter((name) => !declared.has(name));
      if (digest !== undefined && fresh.length > 0) {
        const next = fresh.reduce((schema, name) => declare(schema, name), text);
        wrote = (await port.write(next, digest)).digest;
      }
      fresh.forEach((name) => kept?.(name));
      return fresh.length ? `Declared ${listed(fresh)} in .env.schema. ${where}` : where;
    },
    async release(names) {
      const { text, digest } = await port.read();
      if (digest === undefined || digest !== wrote) throw new StillDeclared(names);
      wrote = undefined;
      const left = withdrawn(text, names);
      if (left !== text) await port.write(left, digest);
    },
  };
}

/**
 * The sink of the workspace open now: the keychain's in the Scratch Pad, the schema's in a
 * project, and none while the shell has not said which it is (it is loading, or failed), so
 * nothing is locked into the wrong place.
 */
export function sinkFor(
  workspace: Readonly<{ name?: string | undefined; scratchpad: boolean }>,
  sinks: Readonly<Record<SecretHolds, SecretSink>>,
): SecretSink | undefined {
  if (workspace.scratchpad) return sinks.values;
  return workspace.name ? sinks.names : undefined;
}
