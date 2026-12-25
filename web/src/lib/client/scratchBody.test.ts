import { describe, expect, it } from 'vitest';
import { sentBody, usedVars, type ScratchBody } from './scratchBody.ts';

const body = (over: Partial<ScratchBody>): ScratchBody => ({
  mode: 'none',
  text: '',
  form: [],
  query: '',
  variables: '',
  ...over,
});

describe('sentBody', () => {
  it('sends nothing for None or empty text, and text and JSON as typed', () => {
    expect(sentBody(body({ mode: 'none', text: 'x' }))).toEqual({});
    expect(sentBody(body({ mode: 'text' }))).toEqual({});
    expect(sentBody(body({ mode: 'text', text: 'hi' }))).toEqual({ body: 'hi' });
    expect(sentBody(body({ mode: 'json', text: '{"a":${var.n}}' }))).toEqual({
      body: '{"a":${var.n}}',
      contentType: 'application/json',
    });
  });

  it('URL-encodes the form rows that are on, keeping their templates', () => {
    const form = [
      { name: 'q', value: 'a b&c', on: true },
      { name: 'user', value: '${var.userId}', on: true },
      { name: 'off', value: '1', on: false },
    ];
    expect(sentBody(body({ mode: 'form', form }))).toEqual({
      body: 'q=a%20b%26c&user=${var.userId}',
      contentType: 'application/x-www-form-urlencoded',
    });
  });

  it('sends GraphQL as a JSON query with its variables, refusing variables that are not JSON', () => {
    expect(sentBody(body({ mode: 'graphql', query: '{ me { id } }' }))).toEqual({
      body: '{"query":"{ me { id } }"}',
      contentType: 'application/json',
    });
    expect(sentBody(body({ mode: 'graphql', query: 'q', variables: '{"id":7}' })).body).toBe(
      '{"query":"q","variables":{"id":7}}',
    );
    expect(sentBody(body({ mode: 'graphql', query: 'q', variables: '{' }))).toEqual({
      problem: 'The GraphQL variables are not JSON.',
    });
  });
});

describe('usedVars', () => {
  it('names each ${var.…} once, ignoring secrets and other templates', () => {
    expect(
      usedVars(['${var.baseUrl}/u/${var.id}', '${secret.TOKEN}', '{"id":"${var.id}"}']),
    ).toEqual(['baseUrl', 'id']);
  });
});
