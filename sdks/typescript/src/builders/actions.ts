import { type InlineFunction, hookRef } from './callback.js';
import { type Field, type Valueish } from './node.js';
import { RunnableNode, type ValueMap } from './request.js';
import { type CallSite, captureSite } from './site.js';

const ACTION_LEAD = ['id', 'call', 'test', 'function', 'command'];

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

  /** The names a `function:` or `test:` action saves, for `vc check`. */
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

/** A `test:`, `function:` or `command:` action. */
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
 * Runs a function: one from a code file, `fn('hooks/seed.ts#seedProducts')`, or an inline one the
 * test runner runs in Node, `fn(async ({vars}) => ({orderId: await seed(vars)}))` (D340).
 */
export const fn = (ref: string | InlineFunction, vars?: ValueMap): OtherAction =>
  start(OtherAction, 'function', hookRef(ref), vars);
/** Runs a shell command in the project root. */
export const command = (text: string): OtherAction => start(OtherAction, 'command', text);
