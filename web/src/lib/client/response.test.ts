import { describe, expect, it } from 'vitest';
import { headline, parseResponse, scalarFields, statusRest, varArg } from './response.ts';

describe('parseResponse', () => {
  it('reads the status, headers and body', () => {
    const response = parseResponse(
      JSON.stringify({
        status: 201,
        headers: { 'content-type': 'application/json', vary: ['accept', 'origin'] },
        body: { id: 'u_1' },
      }),
    );
    expect(response).toEqual({
      status: 201,
      headers: [
        ['content-type', 'application/json'],
        ['vary', 'accept, origin'],
      ],
      body: { id: 'u_1' },
    });
  });

  it('gives undefined for nothing, bad JSON or no status', () => {
    expect(parseResponse(undefined)).toBeUndefined();
    expect(parseResponse('{')).toBeUndefined();
    expect(parseResponse('{"body":1}')).toBeUndefined();
  });
});

describe('scalarFields', () => {
  it('lists the paths of scalars only, skipping keys a dotted path cannot name', () => {
    const body = { id: 'u_1', tags: ['a'], profile: { email: 'e', 'a.b': 1 }, items: [{ n: 1 }] };
    expect(scalarFields(body)).toEqual([
      'body.id',
      'body.tags[0]',
      'body.profile.email',
      'body.items[0].n',
    ]);
  });

  it('offers nothing for a scalar body', () => {
    expect(scalarFields('ok')).toEqual([]);
  });
});

it('takes the first line as the headline and writes vars as name=value', () => {
  expect(headline('200 OK · 148 ms · api expect passed\n{}')).toBe(
    '200 OK · 148 ms · api expect passed',
  );
  expect(varArg('email', 'a=b@x')).toBe('email=a=b@x');
});

describe('statusRest', () => {
  const text = '201 Created · 9 ms · api expect passed\n{}';

  it('drops the status code, and the verdict when the checks chip says it', () => {
    expect(statusRest(text, 201, true)).toBe('Created · 9 ms');
    expect(statusRest('200 OK · 3 ms · api expect failed', 200, true)).toBe('OK · 3 ms');
  });

  it('keeps the verdict when no checks ran, and the code when it is not the status', () => {
    expect(statusRest(text, 201, false)).toBe('Created · 9 ms · api expect passed');
    expect(statusRest(text, 200, true)).toBe('201 Created · 9 ms');
    expect(statusRest(text, undefined, false)).toBe('201 Created · 9 ms · api expect passed');
  });

  it('leaves a verdict that is not at the end of the line', () => {
    expect(statusRest('200 OK · api expect passed · 3 ms', 200, true)).toBe(
      'OK · api expect passed · 3 ms',
    );
  });
});
