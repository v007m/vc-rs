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
  /** From 0 to 1; absent when the verdict is an error or unknown. */
  value?: number;
  verdict: Verdict;
  /** Whether the score could fail its call; a measured entry only reports. */
  gates: boolean;
  /** Why, in a line; absent when the history kept none. A judge's holds its critique. */
  reason?: string;
  /** Whether a model score's verdict came from the verdict cache (D1289). */
  cached?: boolean;
  /** What a judge or embedding score asked (D1248); absent for any other score. */
  model?: ModelDetail;
  /** Which scorer plugin gave the score, and what it said (D1412); absent for any other. */
  plugin?: PluginDetail;
}>;

/** A plugin score's detail: the plugin, its categories and its own verdict, which the
 * threshold in force may overrule. */
export type PluginDetail = Readonly<{
  id: string;
  version?: string;
  categories: readonly string[];
  verdict?: string;
}>;

/** A model score's detail: the model and rubric it was graded by, and each sample's critique. */
export type ModelDetail = Readonly<{
  api?: string;
  model?: string;
  rubric?: string;
  rubricHash?: string;
  samples: readonly Readonly<{ verdict: string; critique?: string }>[];
}>;

/** The most characters of a judge's critique shown (D1249). */
export const critiqueChars = 1000;

/** `0.82`, `0.82 measured`, `unknown` or `error`, then ` cached` for a verdict read from the
 * cache, as the console and the TUI show a score (D1227, D1294). */
export function scoreText(score: ScoreChip): string {
  const value =
    score.verdict === 'unknown'
      ? 'unknown'
      : score.value === undefined
        ? 'error'
        : score.value.toFixed(2);
  const shown = score.gates ? value : `${value} measured`;
  return score.cached ? `${shown} cached` : shown;
}

/** `text` cut to {@link critiqueChars} characters, with `…` when cut. */
export function cut(text: string): string {
  const chars = [...text];
  return chars.length > critiqueChars ? `${chars.slice(0, critiqueChars).join('')}…` : text;
}

type Json = Readonly<Record<string, unknown>>;

const isObject = (value: unknown): value is Json =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

const textOf = (value: unknown): string | undefined =>
  typeof value === 'string' && value !== '' ? value : undefined;

/** A model or plugin score's cache flag and detail from its `raw` JSON text: the one block,
 * `judge`, `embedding` or `plugin`, that carries `cached`. Anything else, or text that does not
 * parse, has none. */
export function modelOf(
  raw: string | null | undefined,
): Pick<ScoreChip, 'cached' | 'model' | 'plugin'> {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw ?? '');
  } catch {
    return {};
  }
  const [key, block] = isObject(parsed) ? (Object.entries(parsed)[0] ?? []) : [];
  if (!isObject(block) || typeof block.cached !== 'boolean') return {};
  if (key === 'plugin') return { cached: block.cached, plugin: pluginOf(block) };
  const samples = Array.isArray(block.samples) ? block.samples.filter(isObject) : [];
  return {
    cached: block.cached,
    model: {
      api: textOf(block.api),
      model: textOf(block.model),
      rubric: textOf(block.rubric),
      rubricHash: textOf(block.rubricHash),
      samples: samples.map((sample) => {
        const critique = textOf(sample.critique);
        return { verdict: String(sample.verdict ?? ''), critique: critique && cut(critique) };
      }),
    },
  };
}

/** A plugin score's `raw.plugin` block as the drawer shows it. */
function pluginOf(block: Json): PluginDetail {
  const categories = Array.isArray(block.categories) ? block.categories : [];
  return {
    id: textOf(block.id) ?? 'plugin',
    version: textOf(block.version),
    categories: categories.filter((one): one is string => typeof one === 'string'),
    verdict: textOf(block.verdict),
  };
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
  /** What the call's asking pipes got, a line each (D1521); absent when it asked nothing, and
   * on a stored run, whose history does not keep them. */
  asked?: readonly string[];
}>;

/** JSON pretty-printed, or the text as it is. */
export function pretty(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}
