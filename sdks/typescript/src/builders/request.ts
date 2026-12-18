import { type CheckLike, checks } from './checks.js';
import { Node, type Valueish } from './node.js';

/** A map of values, each plain data, a template or another builder value. */
export type ValueMap = { readonly [key: string]: Valueish };

/** An auth ID, `'none'`, or a definition with its own vars. */
export type Auth = string | { readonly use: string; readonly vars?: ValueMap };

/** `retry: 2`, or the most attempts and the delay between them. */
export type Retry = number | { readonly max: number; readonly delay?: string };

/** `poll`: re-send until the `until` checks hold, every interval, up to the timeout. */
export interface Poll {
  readonly until: readonly CheckLike[];
  readonly every: string;
  readonly timeout: string;
}

/** `loop`: talk with the api's model until it answers (D1350): at most `max` model calls,
 * `until` checks that end it early, and a simulated `user` that answers each reply (D1371). */
export interface Loop {
  readonly max?: number;
  readonly until?: readonly CheckLike[];
  readonly user?: SimUser;
}

/** `loop.user`: a model api playing the user from `scenario`, for at most `turns` messages,
 * until it writes `stop`. */
export interface SimUser {
  readonly api: string;
  readonly scenario: Valueish;
  readonly turns?: number;
  readonly stop?: string;
}

/** A simulated user: `simUser('users#customer', 'You want a refund.', {turns: 6})`. */
export const simUser = (
  api: string,
  scenario: Valueish,
  options: { readonly turns?: number; readonly stop?: string } = {},
): SimUser => ({ api, scenario, turns: options.turns, stop: options.stop });

/**
 * How vc answers one tool the model calls (D1357): `{result}`, `{results}` (one per call),
 * `{call, vars, result}` (a project api) or `{error}`; text, a list or `file(…)` is shorthand for
 * `{result}`.
 */
export type ToolAnswer =
  | Valueish
  | { readonly result: Valueish }
  | { readonly results: readonly Valueish[] }
  | { readonly call: string; readonly vars?: ValueMap; readonly result?: Valueish }
  | { readonly error: string };

/** `tools`: how vc answers each tool the model calls, by name. */
export type Tools = { readonly [name: string]: ToolAnswer };

/** An `exchange` item that sends one message (`websocket` only). */
export const send = (message: Valueish): Valueish => ({ send: message });

/** An `exchange` item that reads messages: one message check, or several in order. */
export const receive = (...checks: Valueish[]): Valueish => ({
  receive: checks.length === 1 ? checks[0] : checks,
});

/** A skip or allowed failure: the reason, and the date (`YYYY-MM-DD`) it ends. */
export function reasonUntil(reason: string, until?: string): Valueish {
  return until === undefined ? reason : { reason, until };
}

/** The keys every request-shaped node (an api, a test, a `call` action) has. */
export abstract class RequestNode extends Node {
  /** Values for this node; a second call adds to the first. */
  vars(vars: ValueMap): this {
    return this.with('vars', vars, 'merge');
  }

  /** Calls as another identity: `auth('admin')`, `auth('none')`, `auth('login', {user: 'grace'})`. */
  auth(auth: Auth, vars?: ValueMap): this {
    const value: Valueish = typeof auth === 'string' && vars ? { use: auth, vars } : auth;
    return this.with('auth', value);
  }

  headers(headers: ValueMap): this {
    return this.with('headers', headers, 'merge');
  }

  query(query: ValueMap): this {
    return this.with('query', query, 'merge');
  }

  /** The request body; replaces any earlier one. */
  body(body: Valueish): this {
    return this.with('body', body);
  }

  /** Checks; later calls add to them. */
  expect(...items: CheckLike[]): this {
    return this.with('expect', checks(items), 'merge');
  }

  /** Values to keep from the response: `save({userId: body('$.id')})`. */
  save(values: ValueMap): this {
    return this.with('save', values, 'merge');
  }

  /** A duration such as `'5s'`. */
  timeout(duration: string): this {
    return this.with('timeout', duration);
  }

  /** A stream call's `exchange`: `exchange([send({type: 'join'}), receive({type: 'text'})])`. */
  exchange(items: readonly Valueish[]): this {
    return this.with('exchange', items);
  }

  /** How a looped call answers the model's tools: `tools({lookupOrder: {result: {status: 'shipped'}}})`. */
  tools(tools: Tools): this {
    return this.with('tools', tools as Valueish, 'merge');
  }
}

/** The keys a test and a `call` action share beyond the request: retries, polling, repeats. */
export abstract class RunnableNode extends RequestNode {
  retry(retry: Retry): this {
    return this.with('retry', retry);
  }

  poll(poll: Poll): this {
    return this.with('poll', {
      until: checks(poll.until),
      every: poll.every,
      timeout: poll.timeout,
    });
  }

  repeat(times: number): this {
    return this.with('repeat', times);
  }

  /** Talks with the api's model in turns, answering its tools from `tools`: `loop({max: 8})`. */
  loop(loop: Loop = {}): this {
    const until = loop.until === undefined ? undefined : checks(loop.until);
    const user = loop.user as Valueish;
    return this.with('loop', { max: loop.max, until, user } as Valueish);
  }
}
