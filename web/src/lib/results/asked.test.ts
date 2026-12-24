import { describe, expect, it } from 'vitest';
import { askedText } from './asked.ts';

const note = {
  pipe: 'paraphrase',
  api: 'rewriters#mini',
  model: 'mini-1',
  variant: 2,
  cached: false,
  cost: 0.0015,
  rewritesHash: '0123456789ab',
};

describe('askedText', () => {
  it('words a note as the TUI does, with its model and cost', () => {
    expect(askedText(note)).toBe(
      'paraphrase rewriters#mini · variant 2 · mini-1 · $0.0015 · rewrites 0123456789ab',
    );
  });

  it('says cached for a cached note, and leaves out a model or cost it lacks', () => {
    expect(askedText({ ...note, cached: true, cost: null, model: null })).toBe(
      'paraphrase rewriters#mini · variant 2 · cached · rewrites 0123456789ab',
    );
    expect(askedText({ ...note, cost: undefined })).toBe(
      'paraphrase rewriters#mini · variant 2 · mini-1 · rewrites 0123456789ab',
    );
  });
});
