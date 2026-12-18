import { BUILD, type Buildable, type Plain } from './node.js';

/** A literal argument of a pipe or a generator: a number, a boolean or a text without `'`. */
export type Literal = string | number | boolean;

export function formatLiteral(value: Literal): string {
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) throw new TypeError(`${value} is not a literal argument`);
    return String(value);
  }
  if (typeof value === 'boolean') return String(value);
  if (value.includes("'")) {
    throw new TypeError(`a text argument cannot hold ' (no escapes): ${value}`);
  }
  return `'${value}'`;
}

function call(name: string, args: readonly Literal[]): string {
  return args.length === 0 ? name : `${name}(${args.map(formatLiteral).join(', ')})`;
}

/**
 * A `${…}` template. It is written as its text wherever a value goes, and also reads as that
 * text inside a JavaScript template literal (`` `user-${v('id')}` ``).
 */
export class Template implements Buildable {
  readonly #expr: string;

  /** @internal */
  constructor(expr: string) {
    this.#expr = expr;
  }

  /** The expression between `${` and `}`. */
  get expression(): string {
    return this.#expr;
  }

  /** Adds a pipe: `v('price').pipe('number')` is `${var.price | number}`. */
  pipe(name: string, ...args: Literal[]): Template {
    return new Template(`${this.#expr} | ${call(name, args)}`);
  }

  toString(): string {
    return `\${${this.#expr}}`;
  }

  toJSON(): string {
    return this.toString();
  }

  [BUILD](): Plain {
    return this.toString();
  }
}

const IDENT = /^[A-Za-z_][A-Za-z0-9_]*$/;

/** Joins a key onto a template path, quoting it when it is not a plain name. */
export function pathKey(base: string, key: string | number): string {
  if (typeof key === 'number') return `${base}[${key}]`;
  if (IDENT.test(key)) return base ? `${base}.${key}` : key;
  if (key.includes('"')) throw new TypeError(`a key cannot hold " (no escapes): ${key}`);
  return `${base}["${key}"]`;
}

function ref(root: string, path?: string): Template {
  return new Template(path ? `${root}.${path}` : root);
}

/** `${var.<name>}`: a var, such as `v('userId')` or `v('admin.userId')`. */
export const v = (name: string): Template => ref('var', name);
/** `${env.<name>}`: an operating-system environment variable. */
export const env = (name: string): Template => ref('env', name);
/** `${secret.<name>}`: a secret; always redacted. */
export const secret = (name: string): Template => ref('secret', name);
/** `${example.<column>}`: the current row of `examples`. */
export const example = (column?: string): Template => ref('example', column);
/** `${item}` or `${item.<path>}`: the current element of a `forEach`. */
export const item = (path?: string): Template => ref('item', path);
/** `${iteration.index}` or `${iteration.count}` inside a loop. */
export const iteration = (key: 'index' | 'count'): Template => ref('iteration', key);
/** `${tool.<path>}` inside a `tools` entry: `name`, `id`, `args.<name>`, `turn`, `index`, `calls`. */
export const tool = (path: string): Template => ref('tool', path);
/** `${step.<id>.<part>}`: the last response of the action or step with that `id`. */
export const step = (id: string, path?: string): Template => ref(`step.${id}`, path);
/** `${response.<path>}`: the current call's response, in `save`, `expect`, `poll` and cleanup. */
export const response = (path: string): Template => ref('response', path);
/** `${request.<path>}`: the current call's request as sent. */
export const request = (path: string): Template => ref('request', path);
/** `${run.id}`, `${run.startedAt}` or `${run.profiles}`. */
export const run = (key: 'id' | 'startedAt' | 'profiles'): Template => ref('run', key);
/** `${generator.<id>}`: a named generator from the config. */
export const generator = (id: string): Template => ref('generator', id);
/** `${dataset.<id>}`: one of the project's datasets, as a list of rows. */
export const dataset = (id: string): Template => ref('dataset', id);

/** `{$cel: <expression>}`: a value computed with CEL. */
export const expr = (cel: string): Plain => ({ $cel: cel });
/** `{$file: <path>}`: a value read from a file, relative to the YAML file. */
export const file = (path: string): Plain => ({ $file: path });

function gen<A extends (Literal | undefined)[]>(name: string) {
  return (...args: A): Template =>
    new Template(
      `fake.${call(
        name,
        args.filter((arg): arg is Literal => arg !== undefined),
      )}`,
    );
}

const none = (name: string) => gen<[]>(name);
type Count = [count?: number];
type Range = [min?: number, max?: number];

/**
 * `${fake.…}` generators, by Faker's own names: `fake.internet.email()` is
 * `${fake.internet.email}`, `fake.number.int(1, 100)` is `${fake.number.int(1, 100)}`.
 */
export const fake = {
  person: {
    fullName: none('person.fullName'),
    firstName: none('person.firstName'),
    jobTitle: none('person.jobTitle'),
  },
  internet: { email: none('internet.email'), username: none('internet.username') },
  phone: { number: none('phone.number') },
  location: {
    streetAddress: none('location.streetAddress'),
    city: none('location.city'),
    zipCode: none('location.zipCode'),
    country: none('location.country'),
    countryCode: none('location.countryCode'),
  },
  string: {
    uuid: none('string.uuid'),
    alphanumeric: gen<Count>('string.alphanumeric'),
    fromRegExp: gen<[pattern: string]>('string.fromRegExp'),
  },
  lorem: {
    word: none('lorem.word'),
    words: gen<Count>('lorem.words'),
    sentence: none('lorem.sentence'),
    paragraphs: gen<Count>('lorem.paragraphs'),
  },
  number: { int: gen<Range>('number.int'), float: gen<Range>('number.float') },
  commerce: { price: gen<Range>('commerce.price') },
  date: { past: none('date.past'), future: none('date.future'), recent: none('date.recent') },
  helpers: { arrayElement: gen<[Literal, ...Literal[]]>('helpers.arrayElement') },
  /** Shorthand for `fake.internet.email()`. */
  email: none('internet.email'),
} as const;
