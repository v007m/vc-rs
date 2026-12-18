import { describe, expect, it } from 'vitest';
import {
  body,
  dataset,
  env,
  example,
  expr,
  fake,
  file,
  generator,
  is,
  item,
  iteration,
  tool,
  request,
  response,
  run,
  secret,
  step,
  testFile,
  v,
} from '../src/index.js';

const built = (value: Parameters<ReturnType<typeof testFile>['vars']>[0]): unknown =>
  testFile().vars(value).build().tree;

describe('templates', () => {
  it('writes each reference root', () => {
    expect(
      built({
        a: v('userId'),
        b: env('HOME'),
        c: secret('token'),
        d: example('email'),
        e: example(),
        f: item('sku'),
        g: item(),
        h: iteration('index'),
        i: step('made', 'body.id'),
        j: step('made'),
        k: response('body.id'),
        l: request('headers.x'),
        m: run('profiles'),
        n: generator('orderNo'),
        o: dataset('cities'),
        p: tool('args.orderId'),
      }),
    ).toEqual({
      vars: {
        a: '${var.userId}',
        b: '${env.HOME}',
        c: '${secret.token}',
        d: '${example.email}',
        e: '${example}',
        f: '${item.sku}',
        g: '${item}',
        h: '${iteration.index}',
        i: '${step.made.body.id}',
        j: '${step.made}',
        k: '${response.body.id}',
        l: '${request.headers.x}',
        m: '${run.profiles}',
        n: '${generator.orderNo}',
        o: '${dataset.cities}',
        p: '${tool.args.orderId}',
      },
    });
  });

  it('reads as its text in a template literal and in JSON', () => {
    expect(`/users/${v('userId')}`).toBe('/users/${var.userId}');
    expect(JSON.stringify({ a: v('x') })).toBe('{"a":"${var.x}"}');
    expect(v('x').expression).toBe('var.x');
  });

  it('adds pipes with literal arguments', () => {
    expect(String(v('price').pipe('number'))).toBe('${var.price | number}');
    expect(String(v('d').pipe('date', 'YYYY-MM-DD').pipe('upper'))).toBe(
      "${var.d | date('YYYY-MM-DD') | upper}",
    );
    expect(String(v('n').pipe('round', 2, true))).toBe('${var.n | round(2, true)}');
    expect(() => v('x').pipe('default', "it's")).toThrow(/cannot hold '/);
    expect(() => v('x').pipe('round', Number.NaN)).toThrow(/not a literal/);
  });

  it('writes $cel and $file values', () => {
    expect(built({ a: expr('1 + 1'), b: file('data/rows.json') })).toEqual({
      vars: { a: { $cel: '1 + 1' }, b: { $file: 'data/rows.json' } },
    });
  });

  it('reads a body path as a template', () => {
    expect(String(body('$.id'))).toBe('${response.body.id}');
    expect(String(body('items[0].sku'))).toBe('${response.body.items[0].sku}');
    expect(String(body('$'))).toBe('${response.body}');
    expect(String(body('$[0]'))).toBe('${response.body[0]}');
    expect(String(body('total').pipe('number'))).toBe('${response.body.total | number}');
    expect(built({ id: body('$.id') })).toEqual({ vars: { id: '${response.body.id}' } });
  });
});

describe('fake', () => {
  it('writes generators without arguments bare', () => {
    expect(String(fake.person.fullName())).toBe('${fake.person.fullName}');
    expect(String(fake.email())).toBe('${fake.internet.email}');
    expect(String(fake.string.uuid())).toBe('${fake.string.uuid}');
    expect(String(fake.date.past())).toBe('${fake.date.past}');
  });

  it('writes counts, ranges and other arguments', () => {
    expect(String(fake.string.alphanumeric(8))).toBe('${fake.string.alphanumeric(8)}');
    expect(String(fake.lorem.words())).toBe('${fake.lorem.words}');
    expect(String(fake.number.int(1, 100))).toBe('${fake.number.int(1, 100)}');
    expect(String(fake.number.int(5))).toBe('${fake.number.int(5)}');
    expect(String(fake.commerce.price(1, 9.5))).toBe('${fake.commerce.price(1, 9.5)}');
    expect(String(fake.string.fromRegExp('[A-Z]{3}'))).toBe(
      "${fake.string.fromRegExp('[A-Z]{3}')}",
    );
    expect(String(fake.helpers.arrayElement('a', 'b'))).toBe(
      "${fake.helpers.arrayElement('a', 'b')}",
    );
  });

  it('covers the engine catalogue', () => {
    const names = Object.entries(fake).flatMap(([group, gens]) =>
      typeof gens === 'function' ? [group] : Object.keys(gens).map((name) => `${group}.${name}`),
    );
    expect(names.sort()).toEqual(
      [
        'commerce.price',
        'date.future',
        'date.past',
        'date.recent',
        'email',
        'helpers.arrayElement',
        'internet.email',
        'internet.username',
        'location.city',
        'location.country',
        'location.countryCode',
        'location.streetAddress',
        'location.zipCode',
        'lorem.paragraphs',
        'lorem.sentence',
        'lorem.word',
        'lorem.words',
        'number.float',
        'number.int',
        'person.firstName',
        'person.fullName',
        'person.jobTitle',
        'phone.number',
        'string.alphanumeric',
        'string.fromRegExp',
        'string.uuid',
      ].sort(),
    );
  });
});

describe('matchers', () => {
  const m = (matcher: Parameters<ReturnType<typeof testFile>['vars']>[0][string]): unknown =>
    (built({ m: matcher }) as { vars: { m: unknown } }).vars.m;

  it('writes every operator', () => {
    expect(m(is.eq(1))).toEqual({ $eq: 1 });
    expect(m(is.ne('a'))).toEqual({ $ne: 'a' });
    expect(m(is.gt(0))).toEqual({ $gt: 0 });
    expect(m(is.gte('1kb'))).toEqual({ $gte: '1kb' });
    expect(m(is.lt('500ms'))).toEqual({ $lt: '500ms' });
    expect(m(is.lte(9))).toEqual({ $lte: 9 });
    expect(m(is.between(1, 10))).toEqual({ $between: [1, 10] });
    expect(m(is.in(['a', 'b']))).toEqual({ $in: ['a', 'b'] });
    expect(m(is.notIn([1]))).toEqual({ $notIn: [1] });
    expect(m(is.type('integer'))).toEqual({ $type: 'integer' });
    expect(m(is.exists())).toEqual({ $exists: true });
    expect(m(is.exists(false))).toEqual({ $exists: false });
    expect(m(is.empty())).toEqual({ $empty: true });
    expect(m(is.length(3))).toEqual({ $length: 3 });
    expect(m(is.length(is.gt(0)))).toEqual({ $length: { $gt: 0 } });
    expect(m(is.contains('x'))).toEqual({ $contains: 'x' });
    expect(m(is.startsWith('a'))).toEqual({ $startsWith: 'a' });
    expect(m(is.endsWith('z'))).toEqual({ $endsWith: 'z' });
    expect(m(is.regex('^a+$'))).toEqual({ $regex: '^a+$' });
    expect(m(is.regex(/^\d+$/))).toEqual({ $regex: '^\\d+$' });
    expect(m(is.format('uuid'))).toEqual({ $format: 'uuid' });
    expect(m(is.every(is.gt(0)))).toEqual({ $every: { $gt: 0 } });
    expect(m(is.some(is.eq(1)))).toEqual({ $some: { $eq: 1 } });
    expect(m(is.none(is.eq(1)))).toEqual({ $none: { $eq: 1 } });
    expect(m(is.not(is.empty()))).toEqual({ $not: { $empty: true } });
    expect(m(is.allOf(is.gt(0), is.lt(9)))).toEqual({ $allOf: [{ $gt: 0 }, { $lt: 9 }] });
    expect(m(is.anyOf(is.eq(1), is.eq(2)))).toEqual({ $anyOf: [{ $eq: 1 }, { $eq: 2 }] });
    expect(m(is.matches(is.gt(1)))).toEqual({ $gt: 1 });
    expect(m(is.gte(1).and(is.lte(10)))).toEqual({ $gte: 1, $lte: 10 });
    expect(m(is.eq(v('x')))).toEqual({ $eq: '${var.x}' });
  });

  it('refuses regex flags', () => {
    expect(() => is.regex(/a/i)).toThrow(/flags are not supported: \/a\/i/);
  });
});
