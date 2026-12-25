import { describe, expect, it } from 'vitest';
import { shellWord, vcCallLine, yamlOf } from './code.ts';

describe('yamlOf', () => {
  it('writes an api entry as block YAML, quoting what would read back as another type', () => {
    const node = {
      id: 'listUsers',
      name: 'List users',
      method: 'GET',
      path: '/users',
      query: { page: '2', admin: 'true' },
      headers: { accept: 'application/json', 'x-note': 'a: b' },
      expect: { status: 200, body: [{ path: '$.data', len: 3 }, 'raw'] },
      tags: [],
      vars: {},
      empty: '',
      note: null,
    };
    expect(yamlOf(node)).toBe(
      [
        'id: listUsers',
        'name: List users',
        'method: GET',
        'path: /users',
        'query:',
        '  page: "2"',
        '  admin: "true"',
        'headers:',
        '  accept: application/json',
        '  x-note: "a: b"',
        'expect:',
        '  status: 200',
        '  body:',
        '    - path: $.data',
        '      len: 3',
        '    - raw',
        'tags: []',
        'vars: {}',
        'empty: ""',
        'note: null',
        '',
      ].join('\n'),
    );
  });

  it('keeps ${…} templates and URLs bare, and quotes a leading brace or a line break', () => {
    expect(yamlOf({ url: '${var.baseUrl}/u', u: 'https://a.test/x', b: '{x}', n: 'a\nb' })).toBe(
      'url: ${var.baseUrl}/u\nu: https://a.test/x\nb: "{x}"\nn: "a\\nb"\n',
    );
  });
});

describe('vcCallLine', () => {
  it('writes the call with each var as one shell word', () => {
    expect(vcCallLine('users#getUser', ['id=7', 'note=it is'])).toBe(
      "vc call users#getUser --var id=7 --var 'note=it is'",
    );
    expect(vcCallLine('users#deleteUser', [], true)).toBe('vc call users#deleteUser --no-cleanup');
    expect(shellWord("it's")).toBe(`'it'\\''s'`);
  });
});
