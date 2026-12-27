import { describe, expect, it } from 'vitest';
import { bodyFile, toProjectView } from './bar.ts';

const output = (body: unknown) => ({
  exit: 0,
  text: '200 OK',
  notices: [],
  checks: [],
  saved: [],
  responseJson: JSON.stringify({ status: 200, headers: {}, body }),
});

describe('the request bar helpers', () => {
  it('names the view Save to project opens: the import of that one request (D1690)', () => {
    expect(toProjectView('github#listRepos')).toBe(
      '/client?import=scratchpad&only=github%23listRepos',
    );
    expect(new URL(toProjectView('a.b#c'), 'http://x').searchParams.get('only')).toBe('a.b#c');
  });

  it('downloads a JSON body pretty-printed, and text as it came', () => {
    expect(bodyFile(output({ id: 7 }))).toEqual({
      name: 'response.json',
      text: '{\n  "id": 7\n}\n',
    });
    expect(bodyFile(output('<p>hi</p>'))).toEqual({ name: 'response.txt', text: '<p>hi</p>' });
    expect(bodyFile(undefined)).toBeUndefined();
  });
});
