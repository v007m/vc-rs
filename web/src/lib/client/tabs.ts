import type { Row } from './apiForm.ts';
import type { ScratchBodyMode } from './scratchBody.ts';
import { SECRET_ONLY } from './secretSink.ts';
import type { CallType } from './seams.ts';

/**
 * Open Client tabs kept per workspace in `localStorage` (D1691, D1711): an api tab by its full
 * ID, a scratch tab by its request. A header, query param or form field value named like a
 * credential is never kept, nor is such a param's value in the URL, a JSON body's or GraphQL
 * variables' field, a form-like body's pair (D1756), or a GraphQL argument's literal (D1800).
 */
export type KeptScratch = Readonly<{
  kind: 'scratch';
  title: string;
  type: CallType;
  method: string;
  url: string;
  query: readonly Row[];
  headers: readonly Row[];
  body: string;
  bodyMode: ScratchBodyMode;
  /** Form fields, credential-like values dropped as headers' and query params' are. */
  form: readonly Row[];
  gqlQuery: string;
  gqlVariables: string;
  /** The auth definition's ID: a name, never a credential. */
  auth: string;
}>;
export type KeptTab = Readonly<{ kind: 'api'; api: string }> | KeptScratch;
export type KeptTabs = Readonly<{ tabs: readonly KeptTab[]; active: number }>;

/** The storage a tab store reads and writes; `localStorage` in the page. */
export type TabStorage = Pick<Storage, 'getItem' | 'setItem'>;

/**
 * A credential's name, read as the engine's `vc_model::credential()` reads it (D1787): a mark
 * anywhere in the name without its separators, the name `key` itself, a word of its own, or a
 * last word `key` after anything but a data key's word (`client-key`, not `sortKey`, D1797).
 * `crates/model/tests/fixtures/credential-names.json` pins both rules to the same names.
 */
const CREDENTIAL_MARKS: readonly string[] = [
  'token',
  'secret',
  'password',
  'passwd',
  'apikey',
  'accesskey',
  'privatekey',
  'signature',
  'credential',
  'authoriz',
  'session',
  'cookie',
  'jwt',
  'bearer',
];
const CREDENTIAL_WORDS = new Set(['auth', 'sig', 'pwd', 'sid']);
const CREDENTIAL_WHOLE = 'key';
const PLAIN_KEYS = new Set(['sort', 'primary', 'partition', 'idempotency', 'cache', 'foreign']);
const TYPES: readonly CallType[] = ['http', 'sse', 'websocket'];
const MODES: readonly ScratchBodyMode[] = ['none', 'json', 'text', 'form', 'graphql'];

/** Whether a header's value must never be kept: a credential by its name. */
export function credentialHeader(name: string): boolean {
  const bare = name.replace(/[^A-Za-z0-9]/g, '').toLowerCase();
  if (bare === CREDENTIAL_WHOLE || CREDENTIAL_MARKS.some((mark) => bare.includes(mark)))
    return true;
  const words = name
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .split(/[^A-Za-z0-9]+/)
    .filter((word) => word !== '')
    .map((word) => word.toLowerCase());
  if (words.some((word) => CREDENTIAL_WORDS.has(word))) return true;
  const [last, before] = [words.at(-1), words.at(-2)];
  return last === CREDENTIAL_WHOLE && (before === undefined || !PLAIN_KEYS.has(before));
}

/**
 * `rows` as they are kept: a header, query param or form field named like a credential keeps its
 * name, never its value, unless the value is only a `${secret.NAME}` reference (D1845).
 */
export function safeRows(rows: readonly Row[]): Row[] {
  return rows.map(({ name, value, on }) => ({
    name,
    on,
    value: credentialHeader(name) && !SECRET_ONLY.test(value.trim()) ? '' : value,
  }));
}

/** `text` URL-decoded, `+` as a space; as written when it is not valid. */
function decoded(text: string): string {
  try {
    return decodeURIComponent(text.replaceAll('+', ' '));
  } catch {
    return text;
  }
}

/** A `name=value` after `?`, `#`, `&` or another `?`; the value ends at the next of those. */
const PARAM = /([?#&])([^=?#&]*)=([^?#&]*)/g;

/** A URL's `scheme://` (or `//`) and the userinfo before its host, up to the authority's last `@`. */
const USERINFO = /^((?:[a-z][a-z0-9+.-]*:)?\/\/)[^/?#]*@/i;

/**
 * `url` as kept (D1711): no userinfo (`user:pass@`) before the host, and in its query and
 * fragment a param named like a credential (`access_token`, `api_key`) keeps its name with an
 * empty value.
 */
export function safeUrl(url: string): string {
  const bare = url.replace(USERINFO, '$1');
  const at = bare.search(/[?#]/);
  if (at < 0) return bare;
  const tail = bare
    .slice(at)
    .replace(PARAM, (whole, mark: string, name: string) =>
      credentialHeader(decoded(name)) ? `${mark}${name}=` : whole,
    );
  return bare.slice(0, at) + tail;
}

/** `value` with each field named like a credential emptied, at any depth. */
function redacted(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(redacted);
  if (typeof value !== 'object' || value === null) return value;
  const fields = Object.entries(value).map(([name, inner]) => [
    name,
    credentialHeader(name) ? '' : redacted(inner),
  ]);
  return Object.fromEntries(fields);
}

/** A `name=value` pair of a form-like text: at its start, or after `&` or a line break. */
const PAIR = /(^|[&\n])([^=&\n]*)=([^&\n]*)/g;

/**
 * A body or GraphQL variables as kept (D1756): JSON with each field named like a credential
 * emptied at any depth, reformatted only when one was; other text with such a `name=value`
 * pair's value emptied.
 */
export function safeBody(body: string): string {
  let parsed: unknown;
  try {
    parsed = JSON.parse(body);
  } catch {
    return body.replace(PAIR, (whole, mark: string, name: string) =>
      credentialHeader(decoded(name.trim())) ? `${mark}${name}=` : whole,
    );
  }
  const safe = redacted(parsed);
  return JSON.stringify(safe) === JSON.stringify(parsed) ? body : JSON.stringify(safe, null, 2);
}

/**
 * A GraphQL argument or input field given a literal: its name, the `:` and a string, block
 * string or number. Variables (`$pw`), enums and lists are not literals and never match.
 */
const ARGUMENT =
  /([_A-Za-z][_0-9A-Za-z]*)(\s*:\s*)("""[\s\S]*?"""|"(?:[^"\\\n]|\\.)*"|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/g;

/**
 * A GraphQL query as kept (D1800): an argument or input field named like a credential keeps
 * its name with an empty string (`login(password: "")`); the rest of the query as typed.
 */
export function safeQuery(query: string): string {
  return query.replace(ARGUMENT, (whole, name: string, colon: string) =>
    credentialHeader(name) ? `${name}${colon}""` : whole,
  );
}

/** The workspace a page's tabs belong to: the Scratch Pad, or a project by its name's hash. */
export function workspaceOf(
  status: Readonly<{ scratchpad: boolean; name?: string | undefined }>,
): string {
  if (status.scratchpad) return 'scratchpad';
  let hash = 0x811c9dc5;
  for (const c of status.name ?? '') hash = Math.imul(hash ^ c.charCodeAt(0), 0x01000193) >>> 0;
  return `project-${hash.toString(16)}`;
}

function text(value: unknown): string {
  return typeof value === 'string' ? value : '';
}

function rows(value: unknown): Row[] {
  if (!Array.isArray(value)) return [];
  const read = value.map((row: Record<string, unknown>) => ({
    name: text(row?.name),
    value: text(row?.value),
    on: row?.on !== false,
  }));
  return safeRows(read);
}

/** One kept tab read back, or undefined when it is not one. */
function tabOf(value: unknown): KeptTab | undefined {
  if (typeof value !== 'object' || value === null) return undefined;
  const tab = value as Record<string, unknown>;
  if (tab.kind === 'api') return text(tab.api) ? { kind: 'api', api: text(tab.api) } : undefined;
  if (tab.kind !== 'scratch') return undefined;
  const type = TYPES.find((known) => known === tab.type) ?? 'http';
  return {
    kind: 'scratch',
    title: text(tab.title) || 'Untitled request',
    type,
    method: text(tab.method) || 'GET',
    url: safeUrl(text(tab.url)),
    query: rows(tab.query),
    headers: rows(tab.headers),
    body: safeBody(text(tab.body)),
    bodyMode: MODES.find((known) => known === tab.bodyMode) ?? (text(tab.body) ? 'text' : 'none'),
    form: rows(tab.form),
    gqlQuery: safeQuery(text(tab.gqlQuery)),
    gqlVariables: safeBody(text(tab.gqlVariables)),
    auth: text(tab.auth),
  };
}

/** Reads and writes one workspace's tabs; storage that fails or holds junk reads as none. */
export class TabStore {
  readonly key: string;
  readonly #storage: TabStorage | undefined;

  constructor(storage: TabStorage | undefined, workspace: string) {
    this.#storage = storage;
    this.key = `vc.client.tabs:${workspace}`;
  }

  read(): KeptTabs | undefined {
    try {
      const raw: unknown = JSON.parse(this.#storage?.getItem(this.key) ?? 'null');
      if (typeof raw !== 'object' || raw === null) return undefined;
      const { tabs, active } = raw as Record<string, unknown>;
      const kept = Array.isArray(tabs) ? tabs.map(tabOf).filter((tab) => tab !== undefined) : [];
      return { tabs: kept, active: typeof active === 'number' ? active : 0 };
    } catch {
      return undefined;
    }
  }

  write(kept: KeptTabs): void {
    const safe = kept.tabs.map((tab) =>
      tab.kind === 'scratch'
        ? {
            ...tab,
            url: safeUrl(tab.url),
            query: safeRows(tab.query),
            headers: safeRows(tab.headers),
            form: safeRows(tab.form),
            body: safeBody(tab.body),
            gqlQuery: safeQuery(tab.gqlQuery),
            gqlVariables: safeBody(tab.gqlVariables),
          }
        : tab,
    );
    try {
      this.#storage?.setItem(this.key, JSON.stringify({ tabs: safe, active: kept.active }));
    } catch {
      // A full or refused storage keeps the tabs for the page only, as before D1691.
    }
  }
}
