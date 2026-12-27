import type { Row } from './apiForm.ts';
import type { ApiInfo, CallInput, ClientPort, FlowInfo } from './port.ts';
import type { ApiRequest } from './request.svelte.ts';
import { ScratchTab } from './scratch.svelte.ts';
import { noSeams, type AdhocPort, type StreamPort } from './seams.ts';
import { CallTab, message, type CallResult, type VarRow } from './tab.svelte.ts';
import { safeRows, safeUrl, type KeptTab, type KeptTabs } from './tabs.ts';

export type { CallResult, VarRow } from './tab.svelte.ts';

export type ClientTab = CallTab | ScratchTab;

/** How many closed tabs can open again. */
const REOPENABLE = 10;

/**
 * `tab` as kept: an api by ID, or a scratch tab's request. For storage (`safe`) credential-like
 * header, query and form values, and such params' values in the URL, are dropped (D1711); a tab
 * closed in this page keeps them in memory only.
 */
function keptOf(tab: ClientTab, safe: boolean): KeptTab {
  if (tab.kind === 'api') return { kind: 'api', api: tab.api.id };
  const { title, type, method, url, body, bodyMode, gqlQuery, gqlVariables, auth } = tab;
  const copy = (rows: readonly Row[]): Row[] =>
    rows.map(({ name, value, on }) => ({ name, value, on }));
  const kept = (rows: readonly Row[]): Row[] => (safe ? safeRows(rows) : copy(rows));
  return {
    kind: 'scratch',
    title,
    type,
    method,
    url: safe ? safeUrl(url) : url,
    query: kept(tab.query),
    headers: kept(tab.headers),
    body,
    bodyMode,
    form: kept(tab.form),
    gqlQuery,
    gqlVariables,
    auth,
  };
}

/**
 * The Client space's state: the project's apis and flows, and the open tabs (D539). The call
 * members act on the active tab when it is an api tab, so a screen reads `client.request`,
 * `client.result` and so on for whatever tab is in front.
 */
export class ClientSession {
  apis: readonly ApiInfo[] = $state([]);
  flows: readonly FlowInfo[] = $state([]);
  tabs: ClientTab[] = $state([]);
  activeId: string | undefined = $state();
  /**
   * Whether the apis have been read once, so kept tabs can open (D1691). A failed read leaves it
   * unset, so the kept tabs are neither opened nor written over until one succeeds.
   */
  loaded = $state(false);
  /** How many sends this session made, so a history view knows to read again. */
  sent = $state(0);
  #error: string | undefined = $state();
  #next = 1;
  #closed: readonly KeptTab[] = $state([]);
  readonly #port: ClientPort;
  readonly #adhoc: AdhocPort & StreamPort;

  constructor(port: ClientPort, adhoc: AdhocPort & StreamPort = noSeams) {
    this.#port = port;
    this.#adhoc = adhoc;
  }

  get tab(): ClientTab | undefined {
    return this.tabs.find((t) => t.id === this.activeId);
  }

  /** The active tab when it is on an api. */
  get call(): CallTab | undefined {
    const tab = this.tab;
    return tab?.kind === 'api' ? tab : undefined;
  }

  get current(): ApiInfo | undefined {
    return this.call?.api;
  }

  get request(): ApiRequest | undefined {
    return this.call?.request;
  }

  get vars(): VarRow[] {
    return this.tab?.vars ?? [];
  }

  get keep(): boolean {
    return this.call?.keep ?? false;
  }

  set keep(keep: boolean) {
    if (this.call) this.call.keep = keep;
  }

  get sending(): boolean {
    return this.tab?.sending ?? false;
  }

  get result(): CallResult | undefined {
    return this.call?.result;
  }

  get error(): string | undefined {
    return this.#error ?? this.tab?.error;
  }

  get input(): CallInput | undefined {
    return this.call?.input;
  }

  async load(): Promise<void> {
    try {
      [this.apis, this.flows] = await Promise.all([this.#port.apis(), this.#port.flows()]);
      this.#error = undefined;
      this.loaded = true;
    } catch (error) {
      this.#error = message(error);
    }
  }

  /** Brings the api's tab to the front, opening a tab for it when there is none. */
  async open(id: string): Promise<void> {
    const api = this.apis.find((a) => a.id === id);
    if (!api || api.id === this.current?.id) return;
    const open = this.tabs.find((t) => t.kind === 'api' && t.api.id === id);
    if (open) {
      this.activeId = open.id;
      return;
    }
    const tab = new CallTab(this.#port, this.#id(), api);
    this.tabs.push(tab);
    this.activeId = tab.id;
    this.#error = undefined;
    await tab.load();
  }

  /** Opens a scratch tab with no api, or one from history, and brings it to the front. */
  scratch(from?: Readonly<{ method: string; url: string }>): ScratchTab {
    const tab = new ScratchTab(this.#adhoc, this.#id());
    if (from) [tab.method, tab.url, tab.title] = [from.method, from.url, from.url];
    this.tabs.push(tab);
    this.activeId = tab.id;
    return tab;
  }

  /** The open tabs as they are kept (D1691): credential header values dropped. */
  snapshot(): KeptTabs {
    const tabs = this.tabs.map((tab) => keptOf(tab, true));
    return {
      tabs,
      active: Math.max(
        0,
        this.tabs.findIndex((t) => t.id === this.activeId),
      ),
    };
  }

  /**
   * Opens the kept tabs once the apis are read, ahead of any opened before then; an api tab
   * whose api is gone is dropped. A tab already in front stays there.
   */
  async restore(kept: KeptTabs | undefined): Promise<void> {
    if (!kept) return;
    const meanwhile = this.tabs.splice(0);
    for (const saved of kept.tabs) {
      if (saved.kind === 'scratch') this.#reopen(saved);
      const api = saved.kind === 'api' ? this.apis.find((a) => a.id === saved.api) : undefined;
      if (api) this.tabs.push(new CallTab(this.#port, this.#id(), api));
    }
    const restored = this.tabs.slice();
    this.tabs.push(...meanwhile);
    const active = restored[Math.min(kept.active, restored.length - 1)];
    if (meanwhile.length === 0) this.activeId = active?.id;
    await Promise.all(restored.map((tab) => (tab.kind === 'api' ? tab.load() : undefined)));
  }

  #reopen(saved: Extract<KeptTab, { kind: 'scratch' }>): void {
    const tab = new ScratchTab(this.#adhoc, this.#id());
    [tab.title, tab.type, tab.method, tab.url, tab.body] = [
      saved.title,
      saved.type,
      saved.method,
      saved.url,
      saved.body,
    ];
    [tab.bodyMode, tab.gqlQuery, tab.gqlVariables, tab.auth] = [
      saved.bodyMode,
      saved.gqlQuery,
      saved.gqlVariables,
      saved.auth,
    ];
    tab.query = saved.query.map((row) => ({ ...row }));
    tab.headers = saved.headers.map((row) => ({ ...row }));
    tab.form = saved.form.map((row) => ({ ...row }));
    this.tabs.push(tab);
  }

  activate(id: string): void {
    if (this.tabs.some((t) => t.id === id)) this.activeId = id;
  }

  /** Closes a tab; when it was in front, the tab that takes its place comes to the front. */
  close(id: string): void {
    const at = this.tabs.findIndex((t) => t.id === id);
    if (at < 0) return;
    const [gone] = this.tabs.splice(at, 1);
    if (gone) this.#closed = [...this.#closed, keptOf(gone, false)].slice(-REOPENABLE);
    if (gone?.kind === 'scratch') gone.stream.abort();
    if (this.activeId !== id) return;
    this.activeId = this.tabs[Math.min(at, this.tabs.length - 1)]?.id;
  }

  /** Whether a closed tab can open again (⇧⌥T, D1701). */
  get reopenable(): boolean {
    return this.#closed.length > 0;
  }

  /** Opens the tab closed last again, up to the last ten; a scratch tab keeps its values. */
  async reopen(): Promise<void> {
    const kept = this.#closed.at(-1);
    if (!kept) return;
    this.#closed = this.#closed.slice(0, -1);
    if (kept.kind === 'api') {
      await this.open(kept.api);
      return;
    }
    this.#reopen(kept);
    this.activeId = this.tabs.at(-1)?.id;
  }

  /** Moves to the next tab (`-1`: the previous), round the ends. */
  step(by: 1 | -1): void {
    const count = this.tabs.length;
    if (count === 0) return;
    const at = this.tabs.findIndex((t) => t.id === this.activeId);
    this.activeId = this.tabs[(at + by + count) % count]?.id;
  }

  /** Picks the tab at `place`, counted from 1. */
  pick(place: number): void {
    const tab = this.tabs[place - 1];
    if (tab) this.activeId = tab.id;
  }

  addVar(): void {
    this.tab?.addVar();
  }

  removeVar(index: number): void {
    this.tab?.removeVar(index);
  }

  async explain(): Promise<boolean> {
    return (await this.call?.explain()) ?? false;
  }

  async send(keep?: boolean): Promise<void> {
    const tab = this.tab;
    if (!tab) return;
    await tab.send(keep);
    this.sent++;
  }

  async saveAsTest(testId: string, fields: readonly string[]): Promise<string | undefined> {
    return this.call?.saveAsTest(testId, fields);
  }

  #id(): string {
    return `t${this.#next++}`;
  }
}
