// A test's summary (D1325, D1326) as a measure × cell grid: the HTML report reads it ready-made
// from its data (html_data.rs); the run views build it from the wire's `Summary`.

/** How a summary ended. */
export type SummaryStatus = 'passed' | 'failed' | 'allowedFailure' | 'partial';

/** One row: the entry's label on its first row only, what it measures, a value per cell. */
export type GridRow = Readonly<{ label: string; measure: string; values: readonly string[] }>;

/** A summarised test's summary as a table. */
export type SummaryGrid = Readonly<{
  /** `users.crud#listsUsers › summary`. */
  label: string;
  /** The test's full ID. */
  test: string;
  status: SummaryStatus;
  /** `2 cells · 240 instances`, or `partial: 6 of 240 instances ran; gates not judged`. */
  head: string;
  /** Each cell's label; one empty label for a test without a matrix. */
  columns: readonly string[];
  rows: readonly GridRow[];
  /** The first failing gate's failure, or why the summary is partial. */
  message: string | null;
}>;

/** A mark per status, beside its word so it never rests on colour alone (D640). */
export const summaryGlyph: Readonly<Record<SummaryStatus, string>> = {
  passed: '✓',
  failed: '✕',
  allowedFailure: '⚠',
  partial: '–',
};

/** The words a status reads as. */
export const summaryWord: Readonly<Record<SummaryStatus, string>> = {
  passed: 'passed',
  failed: 'failed',
  allowedFailure: 'allowed to fail',
  partial: 'not judged',
};

const known = new Set<string>(Object.keys(summaryGlyph));

/** A status read from untrusted text; anything unknown reads as partial. */
export function summaryStatus(text: string): SummaryStatus {
  return known.has(text) ? (text as SummaryStatus) : 'partial';
}

/** `1 summary failed`, `2 summaries failed`; empty when none did. */
export function summariesFailedLine(failed: number | undefined): string {
  if (!failed) return '';
  return `${failed} ${failed === 1 ? 'summary' : 'summaries'} failed`;
}
