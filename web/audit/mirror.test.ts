import { describe, expect, it } from 'vitest';
import { mirrorOf } from './page.ts';

/** A field as the URL field draws it: an aria-hidden mirror, then the input. */
function field(mirrorText: string | undefined, value: string): HTMLInputElement {
  const wrap = document.createElement('div');
  if (mirrorText !== undefined) {
    const mirror = document.createElement('div');
    mirror.setAttribute('aria-hidden', 'true');
    mirror.innerHTML = mirrorText;
    wrap.append(mirror);
  }
  const input = document.createElement('input');
  input.value = value;
  wrap.append(input);
  return input;
}

describe('mirrorOf', () => {
  it('finds the mirror that draws a clear field’s value', () => {
    const url = '${var.baseUrl}/users';
    const input = field('<span class="tok">${var.baseUrl}</span>/users', url);
    expect(mirrorOf(input, true)?.getAttribute('aria-hidden')).toBe('true');
  });

  it('finds none for a clear field with no mirror, so its value is still measured', () => {
    expect(mirrorOf(field(undefined, 'https://x.example'), true)).toBeUndefined();
  });

  it('finds none when the mirror shows other text, or the field is not clear or empty', () => {
    expect(mirrorOf(field('https://other.example', 'https://x.example'), true)).toBeUndefined();
    expect(mirrorOf(field('https://x.example', 'https://x.example'), false)).toBeUndefined();
    expect(mirrorOf(field('', ''), true)).toBeUndefined();
  });
});
