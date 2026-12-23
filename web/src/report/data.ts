import { askedText, type AskedNote } from '#lib/results/asked.ts';
import { statuses, type Counts, type Status } from '#lib/results/status.ts';
import { summaryStatus, type SummaryGrid } from '#lib/results/summary.ts';
import type { KnownTag, TagRollup } from '#lib/results/tags.ts';
import { usdText } from '#lib/results/transcript.ts';
import {
  modelOf,
  verdict,
  type CheckLine,
  type ExchangeLine,
  type LazyBody,
  type TestRow,
} from '#lib/results/types.ts';

// The report's data files, as `vc-adapter-reporters` writes them (html_data.rs). They are
// untrusted text: the report renders every value as text, never as markup.

export type Summary = Readonly<{
  run: Readonly<{
    id: number;
    status: string;
    startedMs: number;
    durationMs: number;
    profiles: readonly string[];
    seed: number | null;
  }>;
  totals: Partial<Counts> & { summariesFailed?: number };
  lifecycle: readonly Readonly<{ label: string; status: string; message: string | null }>[];
  /** The teardown blocks that failed (D304): `afterAll` with its file, or `afterRun`. */
  teardownFailures: readonly Readonly<{ block: string; file: string | null; message: string }>[];
  files: readonly string[];
  /** Tests per `tests/<shard>` file. */
  shardSize: number;
  /** What the run's model scores asked and cost (D1294); null or absent when it had none. */
  judges?: Judges | null;
  /** Each summarised test's summary as the console's grid (D1326); absent before summaries. */
  summaries?: readonly SummaryGrid[];
  /** The run's rollup by tag (D1452); absent before the rollup was kept. */
  byTag?: readonly TagRollup[];
  /** Each known tag of the run's tests with its registry title and link (D1520); absent before. */
  knownTags?: readonly KnownTag[];
}>;

/** The run's summaries, each status read as a known one. */
export function summariesOf(summary: Summary): SummaryGrid[] {
  return (summary.summaries ?? []).map((grid) => ({ ...grid, status: summaryStatus(grid.status) }));
}

/** The run's model score totals, as the JSON summary gives them. */
export type Judges = Readonly<{
  calls: number;
  cached: number;
  /** USD; null when no call was priced. */
  cost: number | null;
  unknown: number;
  refused: number;
  budgetSpent: boolean;
}>;

/** `judges: 48 calls · 12 cached · $0.0213 · 2 unknown · 1 refused`, as the console's summary
 * shows it: the cost only when a call was priced, the last two only when not zero. */
export function judgesLine(judges: Judges): string {
  const parts = [`${judges.calls} call${judges.calls === 1 ? '' : 's'}`, `${judges.cached} cached`];
  if (judges.cost !== null) {
    parts.push(usdText(judges.cost));
  }
  if (judges.unknown > 0) parts.push(`${judges.unknown} unknown`);
  if (judges.refused > 0) parts.push(`${judges.refused} refused`);
  return `judges: ${parts.join(' · ')}`;
}

/** `[label, name, file index, status, ms, tags]`; the label is unique per test instance. */
export type IndexRow = readonly [
  string,
  string | null,
  number | null,
  string,
  number | null,
  readonly string[],
];

type CheckData = Readonly<{
  label: string;
  passed: boolean;
  expected: string;
  actual: string | null;
  location: string | null;
  /** An `expect.scores` entry's score (D1208); absent on any other check. */
  score?: ScoreData;
}>;

type ScoreData = Readonly<{
  scorer: string;
  value: number | null;
  verdict: string;
  threshold: number | null;
  gates: boolean;
  reason: string;
  /** The scorer's detail as JSON text; null when it gave none. */
  raw: string | null;
}>;

type ExchangeData = Readonly<{
  method: string;
  url: string;
  status: number | null;
  ms: number | null;
  requestHeaders: readonly (readonly [string, string])[];
  responseHeaders: readonly (readonly [string, string])[];
  requestBody: string | null;
  responseBody: string | null;
  /** The stored key of a stream call's messages; absent when it received none. */
  messages?: string;
  truncated: boolean;
  /** What the call's asking pipes got (D1521); absent when it asked nothing. */
  asked?: readonly AskedNote[];
}>;

/** One test's entry in its `tests/<shard>` file. */
export type TestData = Readonly<{
  location: string | null;
  blockedBy: string | null;
  reason: string | null;
  message: string | null;
  checks: readonly CheckData[];
  exchanges: readonly ExchangeData[];
  /** Its looped calls' conversations (D1383); absent in a report written before them. */
  conversations?: readonly ConversationData[];
}>;

/** A looped call's conversation as the report keeps it: its step, the console's loop line and
 * the transcript, masked and with its texts kept as bodies are. */
export type ConversationData = Readonly<{ action: string; headline: string; transcript: unknown }>;

const known = new Set<string>(statuses);

/** A row's outcome; anything unknown reads as skipped. */
function status(text: string): Status {
  return known.has(text) ? (text as Status) : 'skipped';
}

/** The list row of index row `row`. */
export function testRow(row: IndexRow, files: readonly string[]): TestRow {
  const [label, name, file, outcome, ms, tags] = row;
  return {
    key: label,
    label: name ?? label,
    file: file === null ? '' : (files[file] ?? ''),
    status: status(outcome),
    ms: ms ?? undefined,
    tags,
  };
}

/** Each row's number in the index, by its key. */
export function numbersOf(rows: readonly TestRow[]): ReadonlyMap<string, number> {
  return new Map(rows.map((row, number) => [row.key, number]));
}

export function checkLine(check: CheckData): CheckLine {
  return {
    label: check.label,
    passed: check.passed,
    expected: check.expected,
    actual: check.actual ?? undefined,
    location: check.location ?? undefined,
    score: check.score && {
      value: check.score.value ?? undefined,
      verdict: verdict(check.score.verdict),
      gates: check.score.gates,
      reason: check.score.reason || undefined,
      ...modelOf(check.score.raw),
    },
  };
}

/** The exchange with its bodies and messages fetched by `body` on demand. */
export function exchangeLine(
  exchange: ExchangeData,
  body: (hash: string) => Promise<string>,
): ExchangeLine {
  const lazy = (hash: string | null): LazyBody | undefined =>
    hash === null ? undefined : () => body(hash);
  return {
    method: exchange.method,
    url: exchange.url,
    status: exchange.status ?? undefined,
    ms: exchange.ms ?? undefined,
    requestHeaders: exchange.requestHeaders,
    responseHeaders: exchange.responseHeaders,
    requestBody: lazy(exchange.requestBody),
    responseBody: lazy(exchange.responseBody),
    messages: lazy(exchange.messages ?? null),
    truncated: exchange.truncated,
    asked: exchange.asked?.map(askedText),
  };
}

/** Totals with every outcome present. */
export function counts(totals: Partial<Counts>): Counts {
  return {
    passed: totals.passed ?? 0,
    failed: totals.failed ?? 0,
    blocked: totals.blocked ?? 0,
    flaky: totals.flaky ?? 0,
    skipped: totals.skipped ?? 0,
  };
}

/** `teardown failed: afterAll in users.crud, afterRun`, as the console says it; empty when none failed. */
export function teardownLine(failures: Summary['teardownFailures']): string {
  const blocks = failures.map((failed) => (failed.file ? `${failed.block} in ${failed.file}` : failed.block));
  return blocks.length ? `teardown failed: ${blocks.join(', ')}` : '';
}
