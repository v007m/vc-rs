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
  /** The names already in use. */
  names(): Promise<readonly string[]>;
  /** Keeps each secret; gives back what was done, in words that name no value. */
  keep(secrets: readonly Secret[]): Promise<string>;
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
      return (await port.list()).entries.map(({ name }) => name);
    },
    async keep(secrets) {
      for (const { name, value } of secrets) await port.set(name, value);
      return `Stored ${listed(secrets.map(({ name }) => name))} in your OS keychain.`;
    },
  };
}

/**
 * A project's sink: each name `.env.schema` lacks is declared there by one guarded write, and
 * no value goes anywhere. With no `.env.schema` the project checks no names, so none is added.
 */
export function schemaSink(port: SchemaPort): SecretSink {
  return {
    holds: 'names',
    async names() {
      return parseSchema((await port.read()).text).map(({ name }) => name);
    },
    async keep(secrets) {
      const names = secrets.map(({ name }) => name);
      const where = `Set ${listed(names)} in .env or your secrets provider.`;
      const { text, digest } = await port.read();
      if (digest === undefined) return where;
      const declared = new Set(parseSchema(text).map(({ name }) => name));
      const fresh = names.filter((name) => !declared.has(name));
      if (fresh.length === 0) return where;
      await port.write(
        fresh.reduce((schema, name) => declare(schema, name), text),
        digest,
      );
      return `Declared ${listed(fresh)} in .env.schema. ${where}`;
    },
  };
}

/** The sink of the workspace open now: the keychain's in the Scratch Pad, else the schema's. */
export function workspaceSink(
  scratchpad: () => boolean,
  sinks: Readonly<Record<SecretHolds, SecretSink>>,
): SecretSink {
  const pick = () => sinks[scratchpad() ? 'values' : 'names'];
  return {
    get holds() {
      return pick().holds;
    },
    names: () => pick().names(),
    keep: (secrets) => pick().keep(secrets),
  };
}
