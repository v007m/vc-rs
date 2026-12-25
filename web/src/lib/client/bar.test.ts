import { describe, expect, it } from 'vitest';
import { bodyFile, fileIdOf, toProjectView } from './bar.ts';

const output = (body: unknown) => ({
  exit: 0,
  text: '200 OK',
  notices: [],
  checks: [],
  saved: [],
  responseJson: JSON.stringify({ status: 200, headers: {}, body }),
});

describe('the request bar helpers', () => {
  it('names the file an api is in, and the view Save to project opens (D1690)', () => {
    expect(fileIdOf('payments.refunds#partial')).toBe('payments.refunds');
    expect(toProjectView('github#listRepos')).toBe('/client?import=scratchpad&only=github');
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
