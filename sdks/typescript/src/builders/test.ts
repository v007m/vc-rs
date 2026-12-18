import { type Action, CallAction } from './actions.js';
import { type CheckLike, checks } from './checks.js';
import { type Field, type Valueish } from './node.js';
import { type Auth, RunnableNode, type ValueMap, reasonUntil } from './request.js';
import { captureSite } from './site.js';
import type { Matrix, Summary } from './summary.js';

/** Keys a `call` action has that a test with `call` does not. */
const ACTION_ONLY = ['id', 'cleanup', 'cache', 'forEach', 'parallel', 'saves'];

/** What every `call` step of a test with `steps` starts from. */
export interface StepDefaults {
  readonly auth?: Auth;
  readonly headers?: ValueMap;
  readonly query?: ValueMap;
  readonly expect?: readonly CheckLike[];
}

/** One test of a `*.test.yaml` file. */
export class TestBuilder extends RunnableNode {
  /** Tags, added to the file's; later calls add more. */
  tags(...tags: string[]): this {
    return this.with('tags', tags, 'append');
  }

  /** Actions run before this test; later calls add more. */
  before(...actions: Action[]): this {
    return this.with('before', actions, 'append');
  }

  after(...actions: Action[]): this {
    return this.with('after', actions, 'append');
  }

  /**
   * The api the test calls: `call('users#get')`, `call('users#get', {userId})`, or a `call(…)`
   * action, whose vars, checks and other test keys become the test's.
   */
  call(api: string | CallAction, vars?: ValueMap): this {
    if (typeof api === 'string') {
      const site = captureSite();
      const entries: [string, Valueish, 'replace' | 'merge'][] = [['call', api, 'replace']];
      if (vars) entries.push(['vars', vars, 'merge']);
      return this.withAll(entries, site);
    }
    const bad = api.written.filter((f) => ACTION_ONLY.includes(f.key)).map((f) => f.key);
    if (bad.length > 0) {
      throw new TypeError(`a test's call cannot take ${bad.join(', ')}; use before(…) or steps(…)`);
    }
    const lifted = api.written.map((f) => [f.key, f.value, 'replace'] as const);
    const extra = vars ? [['vars', vars, 'merge'] as const] : [];
    return this.withAll([...lifted, ...extra], captureSite());
  }

  /** Several actions in order, instead of `call`; later calls add more. */
  steps(...actions: Action[]): this {
    return this.with('steps', actions, 'append');
  }

  /** What every `call` step starts from (only with `steps`). */
  defaults(defaults: StepDefaults): this {
    const { expect, ...rest } = defaults;
    return this.with('defaults', { ...rest, expect: expect ? checks(expect) : undefined });
  }

  /** One instance per row: a list of maps, `file('…')`, or a template giving a list. */
  examples(rows: readonly ValueMap[] | Valueish): this {
    return this.with('examples', rows as Valueish);
  }

  /** Skips the test, with a reason, until a date (`YYYY-MM-DD`) if given. */
  skip(reason: string, until?: string): this {
    return this.with('skip', reasonUntil(reason, until));
  }

  /** Runs the test, but a failure does not fail the run; `false` takes back the file's. */
  allowFailure(reason: string | false, until?: string): this {
    return this.with('allowFailure', reason === false ? false : reasonUntil(reason, until));
  }

  /** Runs only when another test reuses it with `reuse(…)`. */
  reuseOnly(only = true): this {
    return this.with('reuseOnly', only);
  }

  /** One instance per cell: `matrix({ model: ['gpt-6', 'o3'] })`, crossed with the rows (D1314). */
  matrix(values: Matrix): this {
    return this.with('matrix', values as Valueish, 'merge');
  }

  /**
   * Run-level reducers over the test's scores and calls (D1300):
   * `summary({ scores: { grounded: { passRate: is.gte('90%'), ci: 95 } }, p95: is.lt('2s') })`.
   */
  summary(summary: Summary): this {
    return this.with('summary', summary as Valueish);
  }
}

/** A test: `test('getsCreatedUser', 'Gets a created user').call('users#get')`. */
export function test(id: string, name?: string): TestBuilder {
  const site = captureSite();
  const fields: Field[] = [{ key: 'id', value: id, site }];
  if (name !== undefined) fields.push({ key: 'name', value: name, site });
  return new TestBuilder(fields, site);
}
