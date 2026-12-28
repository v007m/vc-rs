import type { PointerEdit } from '#lib/settings/configEdits.ts';

/** One field of the New auth form: the key it writes, and how it is asked for. */
export type AuthField = Readonly<{
  key: string;
  label: string;
  /** A secret: kept by the workspace's sink, the file reading it as `${secret.NAME}`. */
  secret?: true;
  /** Pasted PEM text, asked for in a text area since it spans lines. */
  pem?: true;
  optional?: true;
  /** The words it takes, the first being the default. */
  choices?: readonly string[];
  /** Written as a list of the words typed, split at spaces and commas. */
  list?: true;
  hint?: string;
}>;

/** A filled field as the file holds it: text, a list, or a secret's reference. */
export type Written = Readonly<Record<string, string | readonly string[]>>;

/** The config entries a filled form makes: the auth, and the client certificate it presents. */
export type Built = Readonly<{
  auth: Readonly<Record<string, unknown>>;
  client?: Readonly<Record<string, unknown>>;
}>;

/** One auth type the New auth form can write (D1726): its label, fields and entries. */
export type AuthKind = Readonly<{
  label: string;
  fields: readonly AuthField[];
  build: (id: string, type: string, values: Written) => Built;
}>;

/** An auth written whole, its fields beside `id` and `type`. */
function plain(id: string, type: string, values: Written): Built {
  return { auth: { id, type, ...values } };
}

/**
 * An `mtls` auth naming the `http.tls.clients` entry `<id>Cert` that holds its PEM; a config's
 * IDs are unique across every kind (V2001), so the two cannot share one.
 */
function certified(id: string, type: string, values: Written): Built {
  const clientCert = `${id}Cert`;
  return { auth: { id, type, clientCert }, client: { id: clientCert, ...values } };
}

const OAUTH: readonly AuthField[] = [
  { key: 'tokenUrl', label: 'Token URL', hint: 'https://login.example.com/oauth/token' },
  { key: 'clientId', label: 'Client ID' },
  { key: 'clientSecret', label: 'Client secret', secret: true },
  { key: 'scopes', label: 'Scopes', list: true, optional: true, hint: 'read write' },
  { key: 'audience', label: 'Audience', optional: true },
];

/**
 * The auth types the form offers, keyed by `type` as the config spells it (syntax reference,
 * Authentication). The rest (`flow`, `jwt`, the other `oauth2*` grants, …) are written in the
 * config (D1844).
 */
export const AUTH_KINDS = {
  bearer: {
    label: 'Bearer token',
    fields: [{ key: 'token', label: 'Token', secret: true }],
    build: plain,
  },
  basic: {
    label: 'Basic',
    fields: [
      { key: 'username', label: 'Username' },
      { key: 'password', label: 'Password', secret: true },
    ],
    build: plain,
  },
  apiKey: {
    label: 'API key',
    fields: [
      { key: 'in', label: 'Sent in', choices: ['header', 'query'] },
      { key: 'name', label: 'Header or parameter name', hint: 'x-api-key' },
      { key: 'value', label: 'Key', secret: true },
    ],
    build: plain,
  },
  oauth2ClientCredentials: { label: 'OAuth 2 (client credentials)', fields: OAUTH, build: plain },
  awsSigV4: {
    label: 'AWS SigV4',
    fields: [
      { key: 'region', label: 'Region', hint: 'us-east-1' },
      { key: 'service', label: 'Service', hint: 'execute-api' },
      { key: 'accessKeyId', label: 'Access key ID', secret: true },
      { key: 'secretAccessKey', label: 'Secret access key', secret: true },
      { key: 'sessionToken', label: 'Session token', secret: true, optional: true },
    ],
    build: plain,
  },
  mtls: {
    label: 'Client certificate',
    fields: [
      { key: 'cert', label: 'Certificate (PEM)', secret: true, pem: true },
      { key: 'key', label: 'Private key (PEM)', secret: true, pem: true },
    ],
    build: certified,
  },
} as const satisfies Readonly<Record<string, AuthKind>>;

export type AuthKindId = keyof typeof AUTH_KINDS;

/** The kinds in the order the form lists them. */
export const KIND_IDS = Object.keys(AUTH_KINDS) as AuthKindId[];

/** `text` as a list field writes it: its words, split at spaces and commas. */
export function words(text: string): string[] {
  return text.split(/[\s,]+/).filter((word) => word !== '');
}

/**
 * Whether the block-style YAML `text` has the key `path` names, each key directly under the
 * one before it. A flow map (`http: {tls: …}`) reads as not having it.
 */
export function hasBlockKey(text: string, path: readonly string[]): boolean {
  let [depth, parent, child] = [0, -1, 0];
  for (const line of text.split(/\r?\n/)) {
    if (/^\s*(#.*)?$/.test(line)) continue;
    const lead = line.length - line.trimStart().length;
    if (depth > 0 && lead <= parent) return false;
    if (depth > 0 && child < 0) child = lead;
    if (lead !== child) continue;
    if (!line.trimStart().startsWith(`${path[depth] ?? ''}:`)) continue;
    [depth, parent, child] = [depth + 1, lead, -1];
    if (depth === path.length) return true;
  }
  return false;
}

/** Adds `value` to the list at `path`: an item at its end, or the list with it when there is none. */
function added(text: string, path: readonly string[], value: unknown): PointerEdit {
  const pointer = `/${path.join('/')}`;
  return hasBlockKey(text, path)
    ? { pointer: `${pointer}/-`, op: 'insert', value }
    : { pointer, op: 'set', value: [value] };
}

/** The guarded edits that add `built` to the config `text`: its client certificate first. */
export function authEdits(built: Built, text: string): PointerEdit[] {
  const client = built.client ? [added(text, ['http', 'tls', 'clients'], built.client)] : [];
  return [...client, added(text, ['auth'], built.auth)];
}
