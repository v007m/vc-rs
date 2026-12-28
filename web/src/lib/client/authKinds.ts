import { token, type PointerEdit } from '#lib/settings/configEdits.ts';
import { Unread, isFlow, type Shape } from './configShape.ts';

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
  /** What text written as is must match, as `vc check` holds it (V2316); a `${…}` is not checked. */
  pattern?: Readonly<{ test: RegExp; says: string }>;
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

/** An `awsSigV4` region or service written as text: lowercase letters, digits and `-` (V2316). */
const SIGNING_NAME = {
  test: /^[a-z0-9-]+$/,
  says: 'takes lowercase letters, digits and -',
} as const;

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
      { key: 'region', label: 'Region', hint: 'us-east-1', pattern: SIGNING_NAME },
      { key: 'service', label: 'Service', hint: 'execute-api', pattern: SIGNING_NAME },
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

/** What New auth… writes into the config, or why it cannot. */
export type Planned = Readonly<{ edits: PointerEdit[] }> | Readonly<{ problem: string }>;

function pointerOf(path: readonly string[]): string {
  return `/${path.map(token).join('/')}`;
}

/**
 * Adds `value` to the list at `path` of the config `shape`: an item at its end when it is a
 * list; the list with it when the key is missing; and when the key, or a map above it, holds
 * nothing (`auth:`, `auth: ~`), that empty key removed first. An existing list is never
 * replaced; a flow list with items (`auth: [{…}]`), which the engine adds to only when empty,
 * an alias or a value not read, which may stand for anything, and a key holding anything else
 * are a problem.
 */
function added(shape: Shape, path: readonly string[], value: unknown): Planned {
  let node: Shape = shape;
  for (const [at, key] of path.entries()) {
    const here = path.slice(0, at);
    if (node instanceof Unread) return unread(here, node);
    if (node === null && at === 0) return { problem: EMPTY };
    if (node === null) {
      const set = { pointer: pointerOf(path), op: 'set', value: [value] } as const;
      return { edits: [{ pointer: pointerOf(here), op: 'remove' }, set] };
    }
    if (!(node instanceof Map))
      return { problem: `${here.join('.') || 'The config'} is not a map.` };
    if (!node.has(key)) return { edits: [{ pointer: pointerOf(path), op: 'set', value: [value] }] };
    node = node.get(key) ?? null;
  }
  if (node instanceof Unread) return unread(path, node);
  if (isFlow(node) && node.length > 0)
    return {
      problem: `${path.join('.')} is written as a flow list; write it as a block list to add here.`,
    };
  if (Array.isArray(node))
    return { edits: [{ pointer: `${pointerOf(path)}/-`, op: 'insert', value }] };
  if (node !== null) return { problem: `${path.join('.')} in the config is not a list.` };
  return {
    edits: [
      { pointer: pointerOf(path), op: 'remove' },
      { pointer: pointerOf(path), op: 'set', value: [value] },
    ],
  };
}

/** Why an empty or comments-only config is not added to: the engine's edits need a map there. */
const EMPTY = 'The config holds nothing yet; write its settings in the editor first.';

/** Why the key at `path` is not edited: it is an alias, or not read (D1854). */
function unread(path: readonly string[], node: Unread): Planned {
  return { problem: `${path.join('.')} is ${node.what}; edit it in the editor.` };
}

/** The guarded edits that add `built` to the config `shape`: its client certificate first. */
export function authEdits(built: Built, shape: Shape): Planned {
  const client = built.client
    ? added(shape, ['http', 'tls', 'clients'], built.client)
    : { edits: [] };
  if ('problem' in client) return client;
  const auth = added(shape, ['auth'], built.auth);
  return 'problem' in auth ? auth : { edits: [...client.edits, ...auth.edits] };
}
