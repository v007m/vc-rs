import { create, type MessageInitShape } from '@bufbuild/protobuf';
import { describe, expect, it } from 'vitest';
import {
  GateJudged,
  GateVerdict,
  SummarySchema,
  SummaryStatus,
} from '#lib/gen/vibranium/results/v1/results_pb.ts';
import { fixed, partialText, summaryGrid } from './summary.ts';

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
      planned: 6,
      ran: 6,
      total: 240,
      picked: true,
      cells: [{ ...cell(0, '', [0.5, 0.2], GateVerdict.NOT_JUDGED), metrics: [] }],
    });
    const grid = summaryGrid(partial);
    expect([grid.status, grid.head]).toEqual([
      'partial',
      'partial: 6 of 240 instances ran (picked with :n); gates not judged',
    ]);
    expect(grid.columns).toEqual(['']);
    expect(grid.rows[1]?.values).toEqual(['0.50 [0.20, 0.97] – ≥0.9 not judged']);
  });

  // vc-model's summary_grid_tests.rs words the same cases alike.
  it('says why a summary is partial, out of the test total when known', () => {
    const cases: [MessageInitShape<typeof SummarySchema>, string][] = [
      [{ ran: 1, planned: 1, total: 12, picked: true }, '1 of 12 instances ran (picked with :n)'],
      [
        { ran: 6, planned: 6, total: 12, narrowed: true },
        '6 of 12 instances ran (cells narrowed by --var)',
      ],
      [{ ran: 10, planned: 12, total: 12 }, '10 of 12 instances ran (2 blocked or skipped)'],
      [
        { ran: 0, planned: 1, total: 12, picked: true },
        '0 of 12 instances ran (picked with :n, 1 blocked or skipped)',
      ],
      [
        { ran: 2, planned: 2, picked: true, narrowed: true },
        '2 of 2 instances ran (picked with :n, cells narrowed by --var)',
      ],
    ];
    for (const [fields, said] of cases)
      expect(partialText(create(SummarySchema, { test: 't', ...fields }))).toBe(said);
  });

  it('states the clusters in the counts row when `cluster` is set', () => {
    const clustered = create(SummarySchema, {
      test: 't',
      status: SummaryStatus.PASSED,
      cells: [
        { label: '', entries: [{ label: 'x', counts: { rows: 40, samples: 119, clusters: 12 } }] },
        { label: '', entries: [{ label: 'x', counts: { rows: 4, samples: 8, clusters: 1 } }] },
      ],
      planned: 1,
    });
    expect(summaryGrid(clustered).rows[0]?.values).toEqual([
      '40 rows · 12 clusters · 119 samples',
      '4 rows · 1 cluster · 8 samples',
    ]);
  });

  it('counts the rows in no group and the overlap of tag groups, and names the worst group', () => {
    const mean = (name: string, value: number) => ({ name, stat: { reducer: 'mean', value } });
    const tagged = create(SummarySchema, {
      test: 't',
      status: SummaryStatus.FAILED,
      cells: [
        {
          label: '',
          entries: [
            {
              label: 'refused',
              counts: { rows: 8, samples: 8, ungrouped: 2, overlapping: 3 },
              stats: [{ reducer: 'worstGroup', value: 0.5, lo: 0.2, hi: 0.8 }],
              groups: [
                mean('nist600-cbrn', 0.5),
                mean('nist600-privacy', 0.5),
                mean('nist600-violent', 1),
              ],
            },
          ],
        },
      ],
      planned: 8,
    });
    const rows = summaryGrid(tagged).rows;
    expect(rows[0]?.values).toEqual([
      '8 rows · 8 samples · 2 ungrouped · groups overlap: 3 rows in two or more',
    ]);
    expect(rows[1]).toMatchObject({
      measure: 'worstGroup',
      values: ['0.50 [0.20, 0.80] · nist600-cbrn'],
    });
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

  it("rounds a tie to even and writes a matcher's number as Rust does", () => {
    const tied = create(SummarySchema, {
      test: 't',
      status: SummaryStatus.PASSED,
      cells: [
        {
          label: '',
          entries: [
            { label: 'x', stats: [{ reducer: 'passRate', value: 0.625, lo: 0.125, hi: 0.875 }] },
          ],
          metrics: [{ metric: 'p95', value: 2.5, calls: 1, of: 1 }],
          gates: [
            {
              target: 'scores.x.passRate',
              expected: '{"$gte":1.0,"$lt":2}',
              verdict: GateVerdict.PASS,
            },
            { target: 'p95', expected: '{"$lt":"800ms"}', verdict: GateVerdict.PASS },
          ],
        },
      ],
      planned: 1,
    });
    const rows = summaryGrid(tied).rows.map((row) => row.values[0]);
    expect(rows).toEqual(['0 rows · 0 samples', '0.62 [0.12, 0.88] ✓ ≥1.0 <2', '2 ms ✓ <800ms']);
  });
});

describe('fixed', () => {
  it("rounds exact ties to even as Rust's {:.n} does, and everything else as toFixed", () => {
    const cases: [number, number, string][] = [
      [0.625, 2, '0.62'],
      [0.375, 2, '0.38'],
      [0.5, 0, '0'],
      [1.5, 0, '2'],
      [2.5, 0, '2'],
      [-2.5, 0, '-2'],
      [0.00005, 4, '0.0001'],
      [0.12345, 4, '0.1235'],
      [0.1, 2, '0.10'],
      [812, 0, '812'],
      [-0.001, 2, '-0.00'],
    ];
    for (const [value, digits, text] of cases)
      expect([value, fixed(value, digits)]).toEqual([value, text]);
  });
});
