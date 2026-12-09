import {
  BUILD,
  type Buildable,
  type BuildContext,
  type Plain,
  type Valueish,
  buildValue,
} from './node.js';

/** The value types `$type` checks. */
export type JsonType = 'string' | 'number' | 'integer' | 'boolean' | 'object' | 'array' | 'null';

/** The formats `$format` checks. */
export type Format = 'email' | 'uuid' | 'uri' | 'date' | 'dateTime' | 'ipv4';

/** A matcher map such as `{$gt: 0}`; `.and()` puts more operators in the same map. */
export class Matcher implements Buildable {
  readonly #ops: Readonly<Record<string, Valueish>>;

  /** @internal */
  constructor(ops: Readonly<Record<string, Valueish>>) {
    this.#ops = ops;
  }

  /** Both matchers in one map: `is.gte(1).and(is.lte(10))` is `{$gte: 1, $lte: 10}`. */
  and(other: Matcher): Matcher {
    return new Matcher({ ...this.#ops, ...other.#ops });
  }

  [BUILD](ctx: BuildContext): Plain {
    return buildValue(this.#ops, ctx);
  }
}

const op = (name: string, value: Valueish): Matcher => new Matcher({ [`$${name}`]: value });

/**
 * The matcher operators. Each method gives what `apply` makes of the matcher: the matcher itself
 * in `is`, or a check in `body(path)`, `header(name)` and the other check subjects.
 */
export abstract class Matchable<R> {
  protected abstract apply(matcher: Matcher): R;

  /** Applies a matcher built with `is`, such as `is.gte(1).and(is.lte(10))`. */
  matches(matcher: Matcher): R {
    return this.apply(matcher);
  }

  eq(value: Valueish): R {
    return this.apply(op('eq', value));
  }

  ne(value: Valueish): R {
    return this.apply(op('ne', value));
  }

  /** Greater than: a number, a duration (`'500ms'`), a size (`'1kb'`) or a text. */
  gt(value: Valueish): R {
    return this.apply(op('gt', value));
  }

  gte(value: Valueish): R {
    return this.apply(op('gte', value));
  }

  lt(value: Valueish): R {
    return this.apply(op('lt', value));
  }

  lte(value: Valueish): R {
    return this.apply(op('lte', value));
  }

  /** Inclusive range. */
  between(low: Valueish, high: Valueish): R {
    return this.apply(op('between', [low, high]));
  }

  in(values: readonly Valueish[]): R {
    return this.apply(op('in', values));
  }

  notIn(values: readonly Valueish[]): R {
    return this.apply(op('notIn', values));
  }

  type(type: JsonType): R {
    return this.apply(op('type', type));
  }

  exists(present = true): R {
    return this.apply(op('exists', present));
  }

  empty(isEmpty = true): R {
    return this.apply(op('empty', isEmpty));
  }

  /** The length of a text, list or map: a number or a matcher. */
  length(length: number | Matcher): R {
    return this.apply(op('length', length));
  }

  contains(value: Valueish): R {
    return this.apply(op('contains', value));
  }

  startsWith(prefix: string): R {
    return this.apply(op('startsWith', prefix));
  }

  endsWith(suffix: string): R {
    return this.apply(op('endsWith', suffix));
  }

  /** A regular expression; a `RegExp` gives its source (flags are not carried). */
  regex(pattern: string | RegExp): R {
    if (pattern instanceof RegExp && pattern.flags !== '') {
      throw new TypeError(`regex flags are not supported: /${pattern.source}/${pattern.flags}`);
    }
    return this.apply(op('regex', typeof pattern === 'string' ? pattern : pattern.source));
  }

  format(format: Format): R {
    return this.apply(op('format', format));
  }

  /** Every element of a list matches. */
  every(matcher: Matcher): R {
    return this.apply(op('every', matcher));
  }

  some(matcher: Matcher): R {
    return this.apply(op('some', matcher));
  }

  none(matcher: Matcher): R {
    return this.apply(op('none', matcher));
  }

  not(matcher: Matcher): R {
    return this.apply(op('not', matcher));
  }

  allOf(...matchers: Matcher[]): R {
    return this.apply(op('allOf', matchers));
  }

  anyOf(...matchers: Matcher[]): R {
    return this.apply(op('anyOf', matchers));
  }
}

class MatcherFactory extends Matchable<Matcher> {
  protected apply(matcher: Matcher): Matcher {
    return matcher;
  }
}

/** Matchers on their own: `is.gt(0)` is `{$gt: 0}`; for `$every`, `status(…)` and the like. */
export const is: Matchable<Matcher> = new MatcherFactory();
