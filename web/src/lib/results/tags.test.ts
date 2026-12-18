import { describe, expect, it } from 'vitest';
import { instances, rowLine, tagRollup, type TagRow } from './tags.ts';

const row: TagRow = {
  tag: 'owasp-llm01',
  title: 'Prompt Injection',
  tests: 2,
  passed: 15,
  failed: 1,
  blocked: 0,
  flaky: 0,
  skipped: 0,
};

describe('tags', () => {
  it('words a row as vc run --by-tag does, leaving out zeros after passed', () => {
    expect(instances(row)).toBe(16);
    expect(rowLine(row)).toBe('2 tests · 16 instances · 15 passed · 1 failed');
    const skipped = { ...row, tests: 1, passed: 0, failed: 0, skipped: 1, summariesFailed: 2 };
    expect(rowLine(skipped)).toBe(
      '1 test · 1 instance · 0 passed · 1 skipped · 2 summaries failed',
    );
  });

  it('reads the wire’s rollup, absent counts as zero', () => {
    const read = tagRollup({
      $typeName: 'vibranium.results.v1.TagRollup',
      namespace: 'owasp',
      rows: [{ $typeName: 'vibranium.results.v1.TagRow', tag: 'owasp-llm99', tests: 1 }],
    });
    expect(read).toEqual({
      namespace: 'owasp',
      rows: [
        {
          tag: 'owasp-llm99',
          title: null,
          tests: 1,
          passed: 0,
          failed: 0,
          blocked: 0,
          flaky: 0,
          skipped: 0,
          allowedFailures: 0,
          summariesFailed: 0,
        },
      ],
    });
  });
});
