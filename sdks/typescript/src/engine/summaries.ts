import type {
  StatJson,
  SummaryGateJson,
  SummaryJson,
} from '../gen/vibranium/results/v1/results_pb.js';
import type { RunEvent } from './events.js';

/** The summary a `summaryFinished` event carries (D1323); `undefined` for any other event. */
export function summaryOf(event: RunEvent): SummaryJson | undefined {
  return event.type === 'summaryFinished' ? event.data.summary : undefined;
}

/** A statistic's place: its cell's label (`model=o3`; none without a matrix), its score label
 * (or `overall`) and its reducer as written (`passRate`, `passAll`, `diff`). */
export interface StatAt {
  readonly cell?: string;
  readonly label: string;
  readonly reducer: string;
}

const cellOf = (summary: SummaryJson, label = '') =>
  summary.cells?.find((cell) => (cell.label ?? '') === label);

/** The statistic at `at`: `summaryStat(s, {cell: 'model=o3', label: 'grounded', reducer: 'passRate'})?.value`. */
export function summaryStat(summary: SummaryJson, at: StatAt): StatJson | undefined {
  const entry = cellOf(summary, at.cell)?.entries?.find((found) => found.label === at.label);
  return entry?.stats?.find((stat) => stat.reducer === at.reducer);
}

/** The gate on `target` (`scores.grounded.passRate`, `overall.mean`, `p95`) in the cell `cell`. */
export function summaryGate(
  summary: SummaryJson,
  target: string,
  cell?: string,
): SummaryGateJson | undefined {
  return cellOf(summary, cell)?.gates?.find((gate) => gate.target === target);
}
