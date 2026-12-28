import { describe, expect, it } from 'vitest';
import { Unread, idsOf, isFlow, parseShape, type Shape } from './configShape.ts';

/** `shape` as plain JSON, maps as objects, for readable expectations. */
function plain(shape: Shape | undefined): unknown {
  if (shape instanceof Unread) return shape.what;
  if (shape instanceof Map) return Object.fromEntries([...shape].map(([k, v]) => [k, plain(v)]));
  if (Array.isArray(shape)) return shape.map(plain);
  return shape;
}

describe('parseShape', () => {
  it('reads block and flow maps and lists, quoted keys and comments', () => {
    const text = `# shop
project: shop
"auth":
  - id: a # the first
    type: bearer
http: {tls: {clients: [{id: p, hosts: ['x.test']}]}}
'it''s': "a\\"b"
`;
    expect(plain(parseShape(text))).toEqual({
      project: 'shop',
      auth: [{ id: 'a', type: 'bearer' }],
      http: { tls: { clients: [{ id: 'p', hosts: ['x.test'] }] } },
      "it's": 'a"b',
    });
  });

  it('reads an empty value, ~ and null as null, and looks through anchors and tags', () => {
    const text = 'a:\nb: ~\nc: null\nd: []\ne: {}\nf: &x\n  - 1\ng: *x\nh: !!str v\ni: |\n  t\n';
    expect(plain(parseShape(text))).toEqual({
      a: null,
      b: null,
      c: null,
      d: [],
      e: {},
      f: ['1'],
      g: 'an alias',
      h: 'v',
      i: '|\n  t',
    });
  });

  it('reads a JSON config, and a document that does not parse as nothing', () => {
    expect(plain(parseShape('{"auth": [{"id": "a"}], "n": null}'))).toEqual({
      auth: [{ id: 'a' }],
      n: null,
    });
    expect(parseShape('auth: [\n  - a: {')).toBeUndefined();
  });

  it('reads a document that starts with --- or a %YAML directive, or ends with ...', () => {
    expect(plain(parseShape('---\nauth: []\n'))).toEqual({ auth: [] });
    expect(plain(parseShape('%YAML 1.2\n---\nauth:\n  - id: a\n...\n'))).toEqual({
      auth: [{ id: 'a' }],
    });
  });

  it('marks an alias as unread, and reads a value with an anchor or a tag', () => {
    const text =
      'base: &d\n  tls: &t\n    clients:\n      - id: p\nhttp: *d\nauth: !!seq\n  - id: a\n';
    expect(plain(parseShape(text))).toEqual({
      base: { tls: { clients: [{ id: 'p' }] } },
      http: 'an alias',
      auth: [{ id: 'a' }],
    });
  });

  it('marks a list written as flow, so New auth… can refuse to add to it', () => {
    const shape = parseShape('a: [x]\nb:\n  - y\nc: []\n');
    const list = (key: string) => (shape instanceof Map ? shape.get(key) : undefined);
    expect([isFlow(list('a')), isFlow(list('b')), isFlow(list('c')), isFlow('x')]).toEqual([
      true,
      false,
      true,
      false,
    ]);
  });
});

describe('idsOf', () => {
  it('finds every id written as text, at any depth', () => {
    const shape = parseShape(
      'profiles:\n  - id: dev\nauth:\n  - id: shop\n    vars: {id: 7}\nhttp: {tls: {clients: [{id: shopCert}]}}\nid: [x]\n',
    );
    expect([...idsOf(shape ?? null)].sort()).toEqual(['7', 'dev', 'shop', 'shopCert']);
  });
});
