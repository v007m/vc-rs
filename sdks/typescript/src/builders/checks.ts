import { Matchable, Matcher } from './matchers.js';
import { type InlineCheck, hookRef } from './callback.js';
import {
  BUILD,
  type Buildable,
  type BuildContext,
  type Mergeable,
  type Plain,
  type Valueish,
  buildValue,
} from './node.js';
import { type CallSite, captureSite } from './site.js';
import { Template, type Literal } from './values.js';

/** One check: a value at a path of the `expect` map, with the call that wrote it. */
export class Check {
  /** @internal */
  constructor(
    readonly path: readonly string[],
    readonly value: Valueish,
    readonly site: CallSite,
    readonly append = false,
  ) {}
}

type Tree = Map<string, TreeNode>;
interface TreeNode {
  value?: Valueish;
  list?: Valueish[];
  site: CallSite;
  children?: Tree;
}

function place(tree: Tree, check: Check): void {
  const [head, ...rest] = check.path;
  if (head === undefined) throw new TypeError('a check needs a path');
  let node = tree.get(head);
  if (rest.length > 0) {
    if (!node?.children) {
      node = { site: check.site, children: new Map() };
      tree.set(head, node);
    }
    place(node.children as Tree, new Check(rest, check.value, check.site, check.append));
    return;
  }
  if (check.append) {
    const list = [...(node?.list ?? []), check.value];
    tree.set(head, { list, site: node?.site ?? check.site });
    return;
  }
  tree.set(head, { value: check.value, site: check.site });
}

function buildTree(tree: Tree, ctx: BuildContext): Plain {
  const out: { [key: string]: Plain } = {};
  for (const [key, node] of tree) {
    const at = ctx.at(key);
    at.record(node.site);
    if (node.children) out[key] = buildTree(node.children, at);
    else if (node.list) out[key] = buildValue(node.list, at);
    else out[key] = buildValue(node.value, at);
  }
  return out;
}

/**
 * The checks of an `expect`, `poll.until` or `defaults.expect` map. A later check at the same path
 * replaces an earlier one where it stood; `custom` checks add up.
 */
export class Expect implements Buildable, Mergeable {
  readonly #checks: readonly Check[];

  /** @internal */
  constructor(checks: readonly Check[]) {
    this.#checks = checks;
  }

  get checks(): readonly Check[] {
    return this.#checks;
  }

  mergeWith(next: Valueish): Valueish {
    if (next instanceof Expect) return new Expect([...this.#checks, ...next.#checks]);
    return next;
  }

  [BUILD](ctx: BuildContext): Plain {
    const tree: Tree = new Map();
    for (const check of this.#checks) place(tree, check);
    return buildTree(tree, ctx);
  }
}

/** What `expect(…)` and `poll({until})` take. */
export type CheckLike = Check | Expect | CheckSubject;

/** Gathers checks into one `Expect`. */
export function checks(items: readonly CheckLike[]): Expect {
  const all = items.flatMap((item) => {
    if (item instanceof Expect) return item.checks;
    if (item instanceof CheckSubject) {
      throw new TypeError(`${item.describe()} needs a matcher, such as .equals(…) or .exists()`);
    }
    return [item];
  });
  return new Expect(all);
}

/** A part of the response a check looks at; each matcher method gives a `Check`. */
export class CheckSubject extends Matchable<Check> {
  readonly #path: readonly string[];

  /** @internal */
  constructor(path: readonly string[]) {
    super();
    this.#path = path;
  }

  protected apply(matcher: Matcher): Check {
    return new Check(this.#path, matcher, captureSite());
  }

  /** A literal: the value must equal it (a map or list matches as written). */
  equals(value: Valueish): Check {
    return new Check(this.#path, value, captureSite());
  }

  /** @internal */
  describe(): string {
    return this.#path.join('.');
  }
}

/** The text of a body path for a template: `$.a.b` and `a.b` are `a.b`; `$` is the root. */
export function bodyPath(path: string): string {
  if (path === '$' || path === '$.') return '';
  if (path.startsWith('$.')) return path.slice(2);
  if (path.startsWith('$[')) return path.slice(1);
  return path;
}

/**
 * A path in the response body: a check subject (`body('$.email').equals('ada@example.com')`), and,
 * where a value goes (`save`, `vars`), the template `${response.body.email}`.
 */
export class BodyPath<P extends string = string> extends CheckSubject implements Buildable {
  readonly #template: Template;
  /** The path as written: `body('$.id').path` is `'$.id'`. */
  readonly path: P;

  /** @internal */
  constructor(path: P) {
    const inner = bodyPath(path);
    super(['body', 'match', inner === '' ? '$' : path.startsWith('$.') ? inner : path]);
    const sep = inner === '' || inner.startsWith('[') ? '' : '.';
    this.#template = new Template(`response.body${sep}${inner}`);
    this.path = path;
  }

  /** The template, with a pipe: `body('total').pipe('number')`. */
  pipe(name: string, ...args: Literal[]): Template {
    return this.#template.pipe(name, ...args);
  }

  override toString(): string {
    return this.#template.toString();
  }

  [BUILD](): Plain {
    return this.#template.toString();
  }
}

/** A path in the response body, to check or to read: `body('$.id')`, `body('items[*].price')`. */
export const body = <const P extends string>(path: P): BodyPath<P> => new BodyPath(path);

/** The response status: a code (`200`), a class (`'2xx'`), several of those, or a matcher. */
export function status(...codes: (number | string)[] | [Matcher]): Check {
  const [first] = codes;
  if (first === undefined) throw new TypeError('status() needs at least one code or a matcher');
  if (first instanceof Matcher) return new Check(['status'], first, captureSite());
  return new Check(['status'], codes.length === 1 ? first : codes, captureSite());
}

/** A response header, case-insensitive: `header('content-type').contains('json')`. */
export const header = (name: string): CheckSubject => new CheckSubject(['headers', name]);
/** A gRPC trailer. */
export const trailer = (name: string): CheckSubject => new CheckSubject(['trailers', name]);
/** A gRPC response's `grpc-message`. */
export const statusMessage = (): CheckSubject => new CheckSubject(['statusMessage']);
/** A `command:` step's exit code, `null` when a signal ended it: `exitCode().equals(0)`. */
export const exitCode = (): CheckSubject => new CheckSubject(['exitCode']);
/** A `command:` step's standard output, raw: `stdout().contains('migrated')`. */
export const stdout = (): CheckSubject => new CheckSubject(['stdout']);
/** A `command:` step's standard error, raw: `stderr().equals('')`. */
export const stderr = (): CheckSubject => new CheckSubject(['stderr']);
/** A timing phase: `timing('total').lt('500ms')`; the token phases are an `ai` stream's. */
export const timing = (
  phase:
    | 'dns'
    | 'connect'
    | 'tls'
    | 'firstByte'
    | 'download'
    | 'total'
    | 'firstToken'
    | 'firstAnswerToken'
    | 'perToken',
): CheckSubject => new CheckSubject(['timing', phase]);
/** An `ai` api's output rate in tokens a second: `rate('outputTokens').gte(20)`. */
export const rate = (metric: 'outputTokens'): CheckSubject => new CheckSubject(['rate', metric]);
/** The body size: `bodySize().lt('1kb')`. */
export const bodySize = (): CheckSubject => new CheckSubject(['body', 'size']);
/** The whole body, compared deeply. */
export const bodyEquals = (value: Valueish): Check =>
  new Check(['body', 'equals'], value, captureSite());
/** A JSON Schema the body must hold to: a map, or `file('schemas/user.json')`. */
export const schema = (value: Valueish): Check =>
  new Check(['body', 'schema'], value, captureSite());
/** A CEL expression that must be true, under a label: `cel('is sorted', 'size(…) > 0')`. */
export const cel = (label: string, expression: string): Check =>
  new Check(['cel', label], expression, captureSite());
/** A custom check: a script `path#export`, or an inline one the test runner runs; several add up. */
export const custom = (fn: string | InlineCheck): Check =>
  new Check(['custom'], { script: hookRef(fn) }, captureSite(), true);
/** A `graphql` api's `errors`: `errors([])` (none), a list of expected errors, or a matcher. */
export const errors = (value: Valueish): Check => new Check(['errors'], value, captureSite());

/** A `jsonrpc` answer's `error`, matched per path as `body.match`: `error({ code: -32001 })`. */
export const error = (value: Valueish): Check => new Check(['error'], value, captureSite());

/** A matcher on the messages a stream call received: `messages({$none: {type: 'close'}})`. */
export const messages = (value: Valueish): Check => new Check(['messages'], value, captureSite());

/** Drops every inherited check and keeps only the ones written here. */
export const replace = (): Check => new Check(['replace'], true, captureSite());
/** An `ai` api's answer, matched per path as `body.match`: `ai({text: {$contains: 'Paris'}})`. */
export const ai = (value: Valueish): Check => new Check(['ai'], value, captureSite());

/** Any other check, at a path of the `expect` map: `check(['errors'], [])`. */
export const check = (path: readonly string[], value: Valueish): Check =>
  new Check(path, value, captureSite());
