import { create } from '@bufbuild/protobuf';
import { describe, expect, it } from 'vitest';
import {
  GateJudged,
  GateVerdict,
  SummarySchema,
  SummaryStatus,
} from '#lib/gen/vibranium/results/v1/results_pb.ts';
import { summaryGrid } from './summary.ts';

/** The reporters' sample (summary_testing.rs): two cells, the second failing at the lower bound. */
function cell(index: number, label: string, [rate, lower]: [number, number], verdict: GateVerdict) {
  const stat = (reducer: string, value: number, lo: number, hi: number) => ({
    reducer,
    value,
    lo,
    hi,
  });
  return {
    cell: index,
    label,
    entries: [
      {
        label: 'grounded',
        counts: { rows: 40, samples: 119, unknown: 1 },
        stats: [stat('passRate', rate, lower, 0.97), { reducer: 'passAll', value: 0.78, k: 3 }],
        groups: [{ name: 'billing', stat: stat('mean', rate + 0.03, 0.8, 0.99) }],
        shares: [{ name: 'refuse', stat: { reducer: 'distance', value: 0.1 } }],
      },
    ],
    metrics: [
      { metric: 'p95', value: 812, calls: 78, of: 80 },
      { metric: 'cost', value: 0.412, calls: 80, of: 80 },
    ],
    gates: [
      {
        target: 'scores.grounded.passRate',
        expected: '{"$gte":0.9}',
        judged: GateJudged.LOWER,
        actual: lower,
        verdict,
      },
    ],
  };
}

const failed = create(SummarySchema, {
  test: 'support.answers#answersRefunds',
  status: SummaryStatus.FAILED,
  cells: [
    cell(0, 'model=gpt-6', [0.93, 0.85], GateVerdict.PASS),
    cell(1, 'model=claude', [0.88, 0.79], GateVerdict.FAIL),
  ],
  failure: { message: 'summary.scores.grounded.passRate: got 0.79 (V5150)', code: 'V5150' },
  planned: 240,
  ran: 240,
});

describe('summaryGrid', () => {
  it('words a summary as the console does: a column per cell, a row per measure', () => {
    const grid = summaryGrid(failed);
    expect([grid.label, grid.status, grid.head]).toEqual([
      'support.answers#answersRefunds › summary',
      'failed',
      '2 cells · 240 instances',
    ]);
    expect(grid.columns).toEqual(['model=gpt-6', 'model=claude']);
    expect(grid.rows.map((row) => [row.label, row.measure, ...row.values])).toEqual([
      ['grounded', 'n', '40 rows · 119 samples · 1 unknown', '40 rows · 119 samples · 1 unknown'],
      ['', 'passRate', '0.93 [0.85, 0.97] ✓ ≥0.9', '0.88 [0.79, 0.97] ✕ ≥0.9 at lower 0.79'],
      ['', 'pass^3', '0.78', '0.78'],
      ['', 'mean · billing', '0.96 [0.80, 0.99]', '0.91 [0.80, 0.99]'],
      ['', 'share · refuse', '0.10', '0.10'],
      ['p95', '', '812 ms (78 of 80 calls)', '812 ms (78 of 80 calls)'],
      ['cost', '', '0.4120 USD', '0.4120 USD'],
    ]);
    expect(grid.message).toContain('V5150');
  });

  it('says how much of a partial summary ran, and marks a gate it could not judge', () => {
    const partial = create(SummarySchema, {
      test: failed.test,
      status: SummaryStatus.PARTIAL,
      planned: 240,
      ran: 6,
      cells: [{ ...cell(0, '', [0.5, 0.2], GateVerdict.NOT_JUDGED), metrics: [] }],
    });
    const grid = summaryGrid(partial);
    expect([grid.status, grid.head]).toEqual([
      'partial',
      'partial: 6 of 240 instances ran; gates not judged',
    ]);
    expect(grid.columns).toEqual(['']);
    expect(grid.rows[1]?.values).toEqual(['0.50 [0.20, 0.97] – ≥0.9 not judged']);
  });

  it('shows a value it has none of as a dash and an unreadable matcher as written', () => {
    const odd = create(SummarySchema, {
      test: 't',
      status: SummaryStatus.FAILED,
      cells: [
        {
          label: '',
          entries: [{ label: 'x', stats: [{ reducer: 'diff' }] }],
          gates: [{ target: 'scores.x.diff', expected: 'not json', verdict: GateVerdict.UNKNOWN }],
        },
      ],
      planned: 1,
    });
    expect(summaryGrid(odd).rows[1]?.values).toEqual(['— ? not json unknown']);
    expect(summaryGrid(odd).head).toBe('1 instance');
  });
});
