import { describe, expect, it } from 'vitest';
import { harOf, hostOf, savable, suggestedSetup } from './recording.ts';
import type { AdhocRequest } from './seams.ts';

function request(url: string, more: Partial<AdhocRequest> = {}): AdhocRequest {
  return { type: 'http', method: 'POST', url, headers: [], query: [], vars: [], ...more };
}

describe('recording', () => {
  it('saves only HTTP requests to a full http(s) URL', () => {
    expect(savable(request('https://api.shop.io/orders'))).toBe(true);
    expect(savable(request('/orders'))).toBe(false);
    expect(savable(request('ftp://shop.io/x'))).toBe(false);
    expect(savable(request('ws://shop.io/chat', { type: 'websocket' }))).toBe(false);
    expect(harOf(request('orders'))).toBeUndefined();
  });

  it('records one HAR 1.2 entry with the query rows, headers and body', () => {
    const har = harOf(
      request('https://api.shop.io/orders?a=1', {
        headers: [['content-type', 'application/json; charset=utf-8']],
        query: [['page', '2']],
        body: '{"sku":"x"}',
      }),
    );
    const log = JSON.parse(har ?? '{}').log;
    expect(log.version).toBe('1.2');
    const entry = log.entries[0].request;
    expect(entry.url).toBe('https://api.shop.io/orders?a=1&page=2');
    expect(entry.queryString).toEqual([
      { name: 'a', value: '1' },
      { name: 'page', value: '2' },
    ]);
    expect(entry.headers).toEqual([
      { name: 'content-type', value: 'application/json; charset=utf-8' },
    ]);
    expect(entry.postData).toEqual({
      mimeType: 'application/json; charset=utf-8',
      text: '{"sku":"x"}',
    });
  });

  it('keeps ${name} placeholders in the path and query as typed, and names the host', () => {
    const typed = request('https://api.shop.io/users/${userId}', { query: [['q', '${term}']] });
    const entry = JSON.parse(harOf(typed) ?? '{}').log.entries[0].request;
    expect(entry.url).toBe('https://api.shop.io/users/${userId}?q=${term}');
    expect(entry.queryString).toEqual([{ name: 'q', value: '${term}' }]);
    expect(hostOf(typed)).toBe('api.shop.io');
  });

  it('types an untyped body as JSON only when it reads as JSON, sized in bytes', () => {
    const entry = (body: string) =>
      JSON.parse(harOf(request('https://shop.io/x', { body })) ?? '{}').log.entries[0].request;
    expect(entry('a=1&b=2').postData.mimeType).toBe('text/plain');
    expect(entry('{"name":"Zoë"}').postData.mimeType).toBe('application/json');
    expect(entry('{"name":"Zoë"}').bodySize).toBe(15);
  });

  it('leaves out postData when there is no body', () => {
    const entry = JSON.parse(harOf(request('http://localhost:7421/users')) ?? '{}').log.entries[0];
    expect(entry.request.postData).toBeUndefined();
    expect(entry.request.bodySize).toBe(0);
  });

  it('suggests a service and base URL from the host, with no sample', () => {
    expect(suggestedSetup(request('https://api.shop.io/orders'))).toEqual({
      service: 'shop',
      baseUrl: 'https://api.shop.io',
      sample: false,
    });
    expect(suggestedSetup(request('http://localhost:7421/users/1')).service).toBe('users');
    expect(suggestedSetup(request('http://10.0.0.2/9lives')).service).toBe('');
    expect(suggestedSetup(request('/users'))).toEqual({ sample: false });
  });
});
