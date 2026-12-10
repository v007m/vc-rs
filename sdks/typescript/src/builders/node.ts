import { type CallSite, captureSite } from './site.js';

/** A YAML node as the engine reads it. */
export type Plain = string | number | boolean | null | Plain[] | { [key: string]: Plain };

export const BUILD: unique symbol = Symbol.for('vibranium.sdk.build');

/** Anything that turns into a YAML node when the file is written. */
export interface Buildable {
  [BUILD](ctx: BuildContext): Plain;
}

/** What a builder method accepts: plain data, templates, matchers and other builders, nested. */
export type Valueish =
  Plain | Buildable | undefined | readonly Valueish[] | { readonly [key: string]: Valueish };

export type NodePath = readonly (string | number)[];

/** The node paths a build visits and the call site recorded at each. */
export class SiteMap {
  readonly #sites = new Map<string, CallSite>();

  set(path: NodePath, site: CallSite): void {
    this.#sites.set(JSON.stringify(path), site);
  }

  get(path: NodePath): CallSite | undefined {
    return this.#sites.get(JSON.stringify(path));
  }

  /** The site recorded at `path` or at its nearest ancestor. */
  nearest(path: NodePath): CallSite | undefined {
    for (let end = path.length; end >= 0; end -= 1) {
      const site = this.get(path.slice(0, end));
      if (site) return site;
    }
    return undefined;
  }

  get size(): number {
    return this.#sites.size;
  }
}

/** Gives each inline function the ID it is written under, `callback:<id>` (D1070). */
export interface CallbackNamer {
  name(fn: object, site: CallSite): string;
}

export class BuildContext {
  readonly #callbacks: CallbackNamer | undefined;

  constructor(
    readonly path: NodePath,
    readonly sites: SiteMap,
    callbacks?: CallbackNamer,
  ) {
    this.#callbacks = callbacks;
  }

  /** Where inline functions get their IDs; a build without one cannot hold them. */
  get callbacks(): CallbackNamer {
    if (!this.#callbacks) throw new TypeError('this build has no place for inline functions');
    return this.#callbacks;
  }

  at(...segments: (string | number)[]): BuildContext {
    return new BuildContext([...this.path, ...segments], this.sites, this.#callbacks);
  }

  record(site: CallSite | undefined): void {
    if (site) this.sites.set(this.path, site);
  }
}

export function isBuildable(value: unknown): value is Buildable {
  return typeof value === 'object' && value !== null && BUILD in value;
}

function isRecord(value: unknown): value is { readonly [key: string]: Valueish } {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Turns a value into plain YAML data; `undefined` entries are dropped. */
export function buildValue(value: Valueish, ctx: BuildContext): Plain {
  if (value === undefined) return null;
  if (isBuildable(value)) return value[BUILD](ctx);
  if (Array.isArray(value)) {
    return value.filter((v) => v !== undefined).map((v, i) => buildValue(v as Valueish, ctx.at(i)));
  }
  if (isRecord(value)) {
    const out: { [key: string]: Plain } = {};
    for (const [key, v] of Object.entries(value)) {
      if (v !== undefined) out[key] = buildValue(v, ctx.at(key));
    }
    return out;
  }
  if (typeof value === 'number' && !Number.isFinite(value)) {
    throw new TypeError(`${String(value)} has no YAML form (at ${ctx.path.join('.')})`);
  }
  return value as Plain;
}

/** One key a builder method set, with the call that set it. */
export interface Field {
  readonly key: string;
  readonly value: Valueish;
  readonly site: CallSite;
}

/** How a second call of the same method combines with the first. */
type Combine = 'replace' | 'append' | 'merge';

function combine(old: Valueish, value: Valueish, how: Combine): Valueish {
  if (how === 'append' && Array.isArray(old) && Array.isArray(value)) return [...old, ...value];
  if (how === 'merge' && isRecord(old) && isRecord(value) && !isBuildable(old)) {
    return { ...old, ...value };
  }
  if (how === 'merge' && isMergeable(old)) return old.mergeWith(value);
  return value;
}

/** A value that knows how to absorb a later one, as `expect` absorbs more checks. */
export interface Mergeable {
  mergeWith(next: Valueish): Valueish;
}

function isMergeable(value: unknown): value is Mergeable {
  return typeof value === 'object' && value !== null && 'mergeWith' in value;
}

/**
 * The base of every builder: an immutable, ordered list of keys. Each method returns a new
 * builder; the old one is unchanged. Keys are written in call order, after the leading keys.
 */
export abstract class Node implements Buildable {
  readonly #fields: readonly Field[];
  readonly #site: CallSite;

  /** @internal Builders start from `test()`, `api()`, `testFile()` and the other functions. */
  constructor(fields: readonly Field[], site: CallSite) {
    this.#fields = fields;
    this.#site = site;
  }

  /** Keys written first, in this order, wherever they were set. */
  protected leadingKeys(): readonly string[] {
    return ['id', 'name'];
  }

  /** The call that created this builder. */
  get site(): CallSite {
    return this.#site;
  }

  protected fields(): readonly Field[] {
    return this.#fields;
  }

  protected with(key: string, value: Valueish, how: Combine = 'replace'): this {
    return this.withAll([[key, value, how]], captureSite());
  }

  protected withAll(
    entries: readonly (readonly [string, Valueish, Combine])[],
    site: CallSite,
  ): this {
    let fields = this.#fields;
    for (const [key, value, how] of entries) {
      const at = fields.findIndex((f) => f.key === key);
      const old = at < 0 ? undefined : fields[at]?.value;
      const next: Field = { key, value: combine(old, value, how), site };
      fields = at < 0 ? [...fields, next] : fields.map((f, i) => (i === at ? next : f));
    }
    return this.copy(fields);
  }

  protected copy(fields: readonly Field[]): this {
    const Ctor = this.constructor as new (fields: readonly Field[], site: CallSite) => this;
    return new Ctor(fields, this.#site);
  }

  /** Sets any keys as written, for YAML keys the builder has no method for. */
  raw(keys: { readonly [key: string]: Valueish }): this {
    const site = captureSite();
    return this.withAll(
      Object.entries(keys).map(([k, v]) => [k, v, 'replace'] as const),
      site,
    );
  }

  [BUILD](ctx: BuildContext): Plain {
    ctx.record(this.#site);
    const lead = this.leadingKeys();
    const ordered = [
      ...lead.flatMap((k) => this.#fields.filter((f) => f.key === k)),
      ...this.#fields.filter((f) => !lead.includes(f.key)),
    ];
    const out: { [key: string]: Plain } = {};
    for (const field of ordered) {
      if (field.value === undefined) continue;
      const at = ctx.at(field.key);
      at.record(field.site);
      out[field.key] = buildValue(field.value, at);
    }
    return out;
  }
}
