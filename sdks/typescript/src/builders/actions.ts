import { type InlineFunction, hookRef } from './callback.js';
import { type Field, type Valueish } from './node.js';
import { RunnableNode, type ValueMap } from './request.js';
import { type CallSite, captureSite } from './site.js';

const ACTION_LEAD = ['id', 'call', 'test', 'script', 'command'];

/** One entry of a lifecycle block or of `steps`. */
export abstract class Action extends RunnableNode {
  protected override leadingKeys(): readonly string[] {
    return ACTION_LEAD;
  }

  /** The action's ID, to read what it saved (`${var.<id>.…}`) or its response (`${step.<id>.…}`). */
  id(id: string): this {
    return this.with('id', id);
  }

  /** Reuses the result across runs for a while: `cache('1h')`, with an optional verifying action. */
  cache(duration: string, verify?: Action): this {
    return this.with('cache', { for: duration, verify });
  }

  /** Runs once per element of a list, a list-valued template, or a `$file`. */
  forEach(list: Valueish): this {
    return this.with('forEach', list);
  }

  /** How many loop iterations run at a time. */
  parallel(count: number): this {
    return this.with('parallel', count);
  }

  /** The names a `script:` or `test:` action saves, for `vc check`. */
  saves(...names: string[]): this {
    return this.with('saves', names, 'append');
  }

  /** `cleanup(false)` keeps what the call made. */
  cleanup(enabled: boolean): this {
    return this.with('cleanup', enabled);
  }
}

/** A `call:` action. */
export class CallAction extends Action {
  /** @internal The fields as written, for a test that lifts them. */
  get written(): readonly Field[] {
    return this.fields();
  }
}

/** A `test:`, `script:` or `command:` action. */
export class OtherAction extends Action {}

function start<T>(
  Ctor: new (fields: readonly Field[], site: CallSite) => T,
  key: string,
  value: Valueish,
  vars?: ValueMap,
): T {
  const site = captureSite();
  const fields: Field[] = [{ key, value, site }];
  if (vars) fields.push({ key: 'vars', value: vars, site });
  return new Ctor(fields, site);
}

/** Calls an api by ID: `call('users#create', {email: fake.email()})`. */
export const call = (api: string, vars?: ValueMap): CallAction =>
  start(CallAction, 'call', api, vars);
/** Runs another test as written: `reuse('shared.flows#logsIn')`. */
export const reuse = (test: string, vars?: ValueMap): OtherAction =>
  start(OtherAction, 'test', test, vars);
/**
 * Runs a script: an export of a code file, `fn('hooks/seed.ts#seedProducts')`, or an inline one the
 * test runner runs in Node, `fn(async ({vars}) => ({orderId: await seed(vars)}))` (D340).
 */
export const fn = (ref: string | InlineFunction, vars?: ValueMap): OtherAction =>
  start(OtherAction, 'script', hookRef(ref), vars);
/** What a background `command:` waits for: one of a localhost port, a url that answers 2xx, or a log text. */
export type Ready =
  { readonly port: Valueish } | { readonly url: Valueish } | { readonly log: Valueish };

/** A `command:` that keeps running after its step: `{ready: {port: 8080}, within: '30s'}`. */
export type Background = {
  /** What tells it is ready. */
  readonly ready: Ready;
  /** How long it may take to be ready; 60s when left out. */
  readonly within?: string;
};

/** Where a `command:` runs and what it adds: `{dir: 'db', env: {PGHOST: '${var.dbHost}'}}`. */
export interface CommandOptions {
  /** The folder it runs in, relative to the project root. */
  readonly dir?: Valueish;
  /** Variables the process gets on top of the run's environment. */
  readonly env?: ValueMap;
  /** Keep it running after the step, which waits until it is ready; the owner's cleanup stops it. */
  readonly background?: Background;
}

/**
 * Runs a command: a shell line, `command('make seed')`, or a program and its arguments with no
 * shell, `command(['printf', '%s', '${var.name}'])`, optionally in another folder with its own
 * variables (D1149). Its `exitCode`, `stdout` and `stderr` are checked with `exitCode()`,
 * `stdout()` and `stderr()`. With `{background: {ready: {port: 8080}}}` it keeps running after
 * the step, which waits until it is ready; the owner's cleanup stops it.
 */
export const command = (
  line: string | readonly Valueish[],
  options: CommandOptions = {},
): OtherAction => {
  const { dir, env, background } = options;
  if (
    typeof line === 'string' &&
    dir === undefined &&
    env === undefined &&
    background === undefined
  ) {
    return start(OtherAction, 'command', line);
  }
  const run = typeof line === 'string' ? { run: line } : { args: line };
  return start(OtherAction, 'command', { ...run, dir, env, background });
};
