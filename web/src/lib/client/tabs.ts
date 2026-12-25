import type { Row } from './apiForm.ts';
import type { ScratchBodyMode } from './scratchBody.ts';
import type { CallType } from './seams.ts';

/**
 * Open Client tabs kept per workspace in `localStorage` (D1691, D1711): an api tab by its full
 * ID, a scratch tab by its request. A header value named like a credential is never kept.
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
  /** Form fields, credential-like values dropped as headers' are. */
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

const CREDENTIAL_NAMES = new Set(['authorization', 'cookie', 'proxy-authorization']);
const CREDENTIAL_WORD = /token|secret|key|password/i;
const TYPES: readonly CallType[] = ['http', 'sse', 'websocket'];
const MODES: readonly ScratchBodyMode[] = ['none', 'json', 'text', 'form', 'graphql'];

/** Whether a header's value must never be kept: a credential by its name. */
export function credentialHeader(name: string): boolean {
  const lower = name.trim().toLowerCase();
  return CREDENTIAL_NAMES.has(lower) || CREDENTIAL_WORD.test(lower);
}

/** `rows` as they are kept: a credential header keeps its name, never its value. */
export function safeHeaders(rows: readonly Row[]): Row[] {
  return rows.map(({ name, value, on }) => ({
    name,
    on,
    value: credentialHeader(name) ? '' : value,
  }));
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

function rows(value: unknown, headers: boolean): Row[] {
  if (!Array.isArray(value)) return [];
  const read = value.map((row: Record<string, unknown>) => ({
    name: text(row?.name),
    value: text(row?.value),
    on: row?.on !== false,
  }));
  return headers ? safeHeaders(read) : read;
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
    url: text(tab.url),
    query: rows(tab.query, false),
    headers: rows(tab.headers, true),
    body: text(tab.body),
    bodyMode: MODES.find((known) => known === tab.bodyMode) ?? (text(tab.body) ? 'text' : 'none'),
    form: rows(tab.form, true),
    gqlQuery: text(tab.gqlQuery),
    gqlVariables: text(tab.gqlVariables),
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
        ? { ...tab, headers: safeHeaders(tab.headers), form: safeHeaders(tab.form) }
        : tab,
    );
    try {
      this.#storage?.setItem(this.key, JSON.stringify({ tabs: safe, active: kept.active }));
    } catch {
      // A full or refused storage keeps the tabs for the page only, as before D1691.
    }
  }
}
