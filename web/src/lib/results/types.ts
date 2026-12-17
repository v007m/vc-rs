import type { Status } from './status.ts';
import type { Timing } from './timing.ts';

/** One test in a list of results: `key` is unique in the list (a test instance's label). */
export type TestRow = Readonly<{
  key: string;
  label: string;
  file: string;
  status: Status;
  ms?: number;
  tags: readonly string[];
}>;

/** One evaluated check: the expected and actual values are already rendered as text. */
export type CheckLine = Readonly<{
  label: string;
  passed: boolean;
  expected: string;
  actual?: string;
  /** `path:line` of the check in the source. */
  location?: string;
  /** An `expect.scores` entry's score (D1208); absent on any other check. */
  score?: ScoreChip;
}>;

/** A score's verdict: `unknown` comes only from a judge, `error` when it could not be scored. */
export type Verdict = 'pass' | 'fail' | 'unknown' | 'error';

/** What a check's score chip shows. */
export type ScoreChip = Readonly<{
  /** From 0 to 1; absent when the verdict is an error. */
  value?: number;
  verdict: Verdict;
  /** Whether the score could fail its call; a measured entry only reports. */
  gates: boolean;
  /** Why, in a line; absent when the history kept none. */
  reason?: string;
}>;

/** `0.82`, `0.82 measured` or `error`, as the console and the TUI show a score (D1227). */
export function scoreText(score: ScoreChip): string {
  const value = score.value === undefined ? 'error' : score.value.toFixed(2);
  return score.gates ? value : `${value} measured`;
}

const verdicts = new Set<string>(['pass', 'fail', 'unknown', 'error']);

/** A verdict as written; anything else reads as an error. */
export function verdict(text: string): Verdict {
  return verdicts.has(text) ? (text as Verdict) : 'error';
}

/** A body that is fetched only when someone looks at it. */
export type LazyBody = () => Promise<string>;

/** One request and its response. */
export type ExchangeLine = Readonly<{
  method: string;
  url: string;
  /** Absent when no response came back. */
  status?: number;
  ms?: number;
  /** The phases of the call, when they were measured. */
  timing?: Timing;
  requestHeaders: readonly (readonly [string, string])[];
  responseHeaders: readonly (readonly [string, string])[];
  requestBody?: LazyBody;
  responseBody?: LazyBody;
  /** What a stream call received, as a JSON list of messages; absent when it received none. */
  messages?: LazyBody;
  /** Whether the bodies or messages were cut at `history.maxBodySize`. */
  truncated: boolean;
}>;

/** JSON pretty-printed, or the text as it is. */
export function pretty(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}
