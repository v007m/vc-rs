import type { Matcher } from './matchers.js';

/**
 * A summary gate: an ordering matcher (D1301), `is.gte('90%')` for a share (`passRate`,
 * `passAny`, `passAll`, `excluded`, `tpr`, `tnr`), a number for the others, a duration for a
 * latency. Every value is literal.
 */
export type SummaryGate =
  Matcher | { readonly [K in '$lt' | '$lte' | '$gt' | '$gte']?: number | string };

/** A literal scalar: a matrix value, a cell's value, a group. */
export type Scalar = string | number | boolean;

/** One `summary.scores` entry: every key measures, and a gate on it also judges (D1300–D1312). */
export interface SummaryEntry {
  readonly passRate?: SummaryGate;
  readonly mean?: SummaryGate;
  /** Gates judge this interval's bound, not the point (D1305). */
  readonly ci?: 80 | 90 | 95 | 99;
  /** The k of pass@k and pass^k; the samples per row unless written. */
  readonly k?: number;
  /** pass@k (Chen 2021): a whole number k to measure it, or a gate. */
  readonly passAny?: number | SummaryGate;
  /** pass^k (τ-bench): a whole number k to measure it, or a gate. */
  readonly passAll?: number | SummaryGate;
  /** An example column whose values make the groups, or `tag:<ns>` for each row's tags in a namespace. */
  readonly groupBy?: string;
  /** The group `gap` is measured from. */
  readonly groupBaseline?: Scalar;
  readonly gap?: SummaryGate;
  /** The lowest group mean; needs `groupBy`. */
  readonly worstGroup?: SummaryGate;
  readonly entropy?: SummaryGate;
  /** Each category's share; with a `reference` summing to 1, `distance` gates the total variation. */
  readonly distribution?: {
    readonly reference?: Readonly<Record<string, number>>;
    readonly distance?: SummaryGate;
  };
  /** The paired difference from the summary's `baseline`. */
  readonly diff?: SummaryGate;
  /** The share of samples left out: unknown, error or missing. */
  readonly excluded?: SummaryGate;
  /** An example column of human `pass`/`fail` labels, for `tpr`, `tnr` and `kappa`. */
  readonly labels?: string;
  readonly tpr?: SummaryGate;
  readonly tnr?: SummaryGate;
  readonly kappa?: SummaryGate;
}

/** `overall`: each instance's weighted mean of the entries (D1311). */
export type OverallEntry = Pick<SummaryEntry, 'mean' | 'passRate' | 'ci' | 'diff' | 'excluded'>;

/** What `diff` compares with: a cell of the test's matrix, or another test over the same rows. */
export type Baseline =
  { readonly cell: Readonly<Record<string, Scalar>> } | { readonly test: string };

/** A metric of each cell's calls: `cost` in USD, the rest durations. */
export type SummaryMetric =
  | 'cost'
  | 'p50'
  | 'p90'
  | 'p95'
  | 'p99'
  | 'max'
  | 'firstTokenP50'
  | 'firstTokenP95'
  | 'firstTokenP99'
  | 'perTokenP95';

/** A test's `summary`: run-level reducers over its scores and calls (D1300). */
export type Summary = {
  /** Entries by `expect.scores` label. */
  readonly scores?: Readonly<Record<string, SummaryEntry>>;
  readonly overall?: OverallEntry;
  /** An example column: rows sharing its value are one unit of the intervals (D1306). */
  readonly cluster?: string;
  readonly baseline?: Baseline;
} & { readonly [M in SummaryMetric]?: SummaryGate };

/** A test's `matrix`: each var's literal values; one instance per cell, crossed with the rows. */
export type Matrix = Readonly<Record<string, readonly Scalar[]>>;
