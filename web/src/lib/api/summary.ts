import {
  GateJudged,
  GateVerdict,
  SummaryStatus as WireStatus,
  type CellSummary,
  type EntrySummary,
  type MetricSummary,
  type SampleCounts,
  type Stat,
  type Summary,
  type SummaryGate,
} from '#lib/gen/vibranium/results/v1/results_pb.ts';
import type { GridRow, SummaryGrid, SummaryStatus } from '#lib/results/summary.ts';

// A wire `Summary` as the grid the console and the HTML report show (D1340): vc-model's
// summary_grid.rs, worded the same, so a run reads alike on every surface.

const statuses: Readonly<Record<WireStatus, SummaryStatus>> = {
  [WireStatus.UNSPECIFIED]: 'partial',
  [WireStatus.PASSED]: 'passed',
  [WireStatus.FAILED]: 'failed',
  [WireStatus.ALLOWED_FAILURE]: 'allowedFailure',
  [WireStatus.PARTIAL]: 'partial',
};

/** The bound matchers a gate is written with, and how a grid shows them. */
const bounds: Readonly<Record<string, string>> = { $gte: '≥', $gt: '>', $lte: '≤', $lt: '<' };

/** `1 cell`, `2 cells`. */
function counted(count: number, word: string): string {
  return count === 1 ? `1 ${word}` : `${count} ${word}s`;
}

function head(summary: Summary, status: SummaryStatus): string {
  if (status === 'partial') {
    return `partial: ${summary.ran} of ${summary.planned} instances ran; gates not judged`;
  }
  const instances = counted(summary.planned, 'instance');
  const matrix = summary.cells.length > 1 || summary.cells.some((cell) => cell.label !== '');
  return matrix ? `${counted(summary.cells.length, 'cell')} · ${instances}` : instances;
}

/** `40 rows · 119 samples · 1 unknown`, naming each exclusion there was. */
function countsText(counts: SampleCounts | undefined): string {
  const {
    rows = 0,
    samples = 0,
    unknown = 0,
    error = 0,
    missing = 0,
    short = 0,
    unlabelled = 0,
  } = counts ?? {};
  const excluded: [number, string][] = [
    [unknown, 'unknown'],
    [error, 'error'],
    [missing, 'missing'],
    [short, 'short'],
    [unlabelled, 'unlabelled'],
  ];
  const words = [counted(rows, 'row'), counted(samples, 'sample')];
  for (const [count, word] of excluded) if (count > 0) words.push(`${count} ${word}`);
  return words.join(' · ');
}

/** `passRate`, or `pass@3` and `pass^3` with their k. */
function measure(stat: Stat): string {
  const k = stat.k === undefined ? 'k' : String(stat.k);
  if (stat.reducer === 'passAny') return `pass@${k}`;
  if (stat.reducer === 'passAll') return `pass^${k}`;
  return stat.reducer;
}

/** `0.93 [0.85, 0.97]`, `0.93` without an interval, `—` with no value. */
export function statText(stat: Stat | undefined): string {
  if (stat?.value === undefined) return '—';
  const value = stat.value.toFixed(2);
  return stat.lo === undefined || stat.hi === undefined
    ? value
    : `${value} [${stat.lo.toFixed(2)}, ${stat.hi.toFixed(2)}]`;
}

/** `0.4120 USD`, `812 ms`, with `(78 of 80 calls)` when some calls had no value. */
function metricText(metric: MetricSummary): string {
  const value =
    metric.value === undefined
      ? '—'
      : metric.metric === 'cost'
        ? `${metric.value.toFixed(4)} USD`
        : `${metric.value.toFixed(0)} ms`;
  return metric.calls < metric.of ? `${value} (${metric.calls} of ${metric.of} calls)` : value;
}

/** A gate's matcher as written, compactly: `{"$gte": 0.9}` as `≥0.9`. */
function expectedText(text: string): string {
  let matcher: unknown;
  try {
    matcher = JSON.parse(text);
  } catch {
    return text;
  }
  if (typeof matcher !== 'object' || matcher === null || Array.isArray(matcher)) return text;
  return Object.entries(matcher as Record<string, unknown>)
    .map(
      ([name, value]) =>
        `${bounds[name] ?? ''}${typeof value === 'string' ? value : JSON.stringify(value)}`,
    )
    .join(' ');
}

/** `✓ ≥0.9`, `✕ ≥0.9 at lower 0.79`, `? ≥0.9 unknown`, `! ≥0.9 not computed`, `– ≥0.9 not judged`. */
function mark(gate: SummaryGate): string {
  const expected = expectedText(gate.expected);
  const actual = gate.actual === undefined ? '' : gate.actual.toFixed(2);
  const bound =
    gate.judged === GateJudged.LOWER
      ? ` at lower ${actual}`
      : gate.judged === GateJudged.UPPER
        ? ` at upper ${actual}`
        : '';
  const marks: Readonly<Record<GateVerdict, string>> = {
    [GateVerdict.UNSPECIFIED]: `– ${expected} not judged`,
    [GateVerdict.PASS]: `✓ ${expected}`,
    [GateVerdict.FAIL]: `✕ ${expected}${bound}`,
    [GateVerdict.UNKNOWN]: `? ${expected} unknown`,
    [GateVerdict.ERROR]: `! ${expected} not computed`,
    [GateVerdict.NOT_JUDGED]: `– ${expected} not judged`,
  };
  return marks[gate.verdict];
}

function withMark(value: string, gates: readonly SummaryGate[], target: string): string {
  const gate = gates.find((found) => found.target === target);
  return gate ? `${value} ${mark(gate)}` : value;
}

/** The rows built so far, keyed by group and measure. */
class Rows {
  readonly rows: { label: string; measure: string; values: string[] }[] = [];
  readonly #keys: string[] = [];
  readonly #groups = new Set<string>();
  constructor(readonly width: number) {}

  put(group: string, measure: string, column: number, value: string): void {
    const key = `${group}\u0000${measure}`;
    let at = this.#keys.indexOf(key);
    if (at < 0) {
      const label = this.#groups.has(group) ? '' : group;
      this.#groups.add(group);
      this.rows.push({ label, measure, values: Array<string>(this.width).fill('') });
      this.#keys.push(key);
      at = this.rows.length - 1;
    }
    const row = this.rows[at];
    if (row) row.values[column] = value;
  }

  entry(column: number, cell: CellSummary, entry: EntrySummary): void {
    const label = entry.label;
    const prefix = label === 'overall' ? 'overall' : `scores.${label}`;
    this.put(label, 'n', column, countsText(entry.counts));
    for (const stat of entry.stats) {
      const path = stat.reducer === 'distance' ? 'distribution.distance' : stat.reducer;
      this.put(
        label,
        measure(stat),
        column,
        withMark(statText(stat), cell.gates, `${prefix}.${path}`),
      );
    }
    for (const part of entry.groups)
      this.put(label, `mean · ${part.name}`, column, statText(part.stat));
    for (const part of entry.shares)
      this.put(label, `share · ${part.name}`, column, statText(part.stat));
  }
}

/** `summary` as its grid, named `<test> › summary`. */
export function summaryGrid(summary: Summary): SummaryGrid {
  const status = statuses[summary.status] ?? 'partial';
  const rows = new Rows(summary.cells.length);
  summary.cells.forEach((cell, column) => {
    for (const entry of cell.entries) rows.entry(column, cell, entry);
    for (const metric of cell.metrics) {
      rows.put(metric.metric, '', column, withMark(metricText(metric), cell.gates, metric.metric));
    }
  });
  return {
    label: `${summary.test} › summary`,
    test: summary.test,
    status,
    head: head(summary, status),
    columns: summary.cells.map((cell) => cell.label),
    rows: rows.rows as GridRow[],
    message: summary.failure?.message ?? null,
  };
}
