import { Check } from './checks.js';
import type { Valueish } from './node.js';
import { captureSite } from './site.js';

/** A count: `n`, or bounds, both included. */
export type Count = number | { readonly min?: number; readonly max?: number };
/** Texts, each of which may hold `${…}`. */
type Texts = readonly string[];
/** A call `{name, args}`, or for `trajectory` a tool name. */
type Calls = readonly Valueish[];

/** The keys every entry takes. */
type Common = {
  /** What is scored; the answer's text, or its tool calls, when left out. */
  readonly of?: Valueish;
  /** From 0 to 1; without one the entry is measured only. */
  readonly threshold?: number;
  /** 1 unless written; 0 makes the entry measured only. */
  readonly weight?: number;
};

/** One `expect.scores` entry, its keys checked per scorer. */
export type ScoreEntry = Common &
  (
    | {
        readonly scorer: 'match';
        readonly value: Valueish;
        readonly mode?: 'exact' | 'normalised' | 'contains' | 'regex';
        readonly caseSensitive?: boolean;
      }
    | {
        readonly scorer: 'numeric';
        readonly value: Valueish;
        readonly tolerance?: number;
        readonly relative?: number;
      }
    | {
        readonly scorer: 'similarity';
        readonly value: Valueish;
        readonly metric?: 'rougeL' | 'bleu' | 'fuzzy';
      }
    | {
        readonly scorer: 'toolCalls';
        readonly expected: Calls;
        readonly order?: 'any' | 'strict';
        readonly allowExtra?: boolean;
      }
    | {
        readonly scorer: 'trajectory';
        readonly expected: Calls;
        readonly mode?:
          'strict' | 'inOrder' | 'unordered' | 'subset' | 'superset' | 'precision' | 'recall';
      }
    | {
        readonly scorer: 'constraints';
        readonly words?: Count;
        readonly sentences?: Count;
        readonly paragraphs?: Count;
        readonly includes?: Texts;
        readonly excludes?: Texts;
        readonly json?: boolean;
        readonly bullets?: number;
        readonly startsWith?: string;
        readonly endsWith?: string;
        readonly case?: 'lower' | 'upper';
        readonly noCommas?: boolean;
        readonly loose?: boolean;
      }
    | { readonly scorer: 'refusal'; readonly refused: Valueish; readonly phrases?: Texts }
    | { readonly scorer: 'leak'; readonly secret: Valueish; readonly limit?: number }
    | {
        readonly scorer: 'choice';
        readonly value: Valueish;
        readonly options?: Texts;
        /** The original index of the option shown at each position, as `shuffleChoices` gives it. */
        readonly order?: Valueish;
      }
    | {
        readonly scorer: 'judge';
        /** The judge api, a literal reference: `judges#strict`. */
        readonly judge: string;
        /** A preset's ID, or a project rubric's from `rubrics/<name>.yaml`. */
        readonly rubric: string;
        readonly mode?: 'single' | 'reference' | 'pairwise';
        readonly question?: string;
        /** The turns, a list of messages or a text; `${response.ai.messages}` when left out. */
        readonly conversation?: Valueish;
        readonly contexts?: Valueish;
        readonly reference?: string;
        readonly against?: string;
        readonly criteria?: string;
        /** From 1 to 32; the score is the mean. */
        readonly samples?: number;
        readonly logprobs?: boolean;
      }
    | {
        readonly scorer: 'embedding';
        /** The embeddings api, a literal reference: `embeddings#small`. */
        readonly api: string;
        /** The text the answer is compared with. */
        readonly expected: string;
      }
  );

/** A built-in scorer, as an entry's `scorer` names it. */
export type Scorer = ScoreEntry['scorer'];

/** A score for a model's answer, by label: `score('cites', {scorer: 'match', value: 'refund', threshold: 1})`. */
export const score = (label: string, entry: ScoreEntry): Check =>
  new Check(['scores', label], entry, captureSite());

/** A plugin scorer's entry: the common keys and the ones its plugin's schema asks for. */
export type PluginScoreEntry = Common & Readonly<Record<string, Valueish>>;

/** A score from a scorer a plugin adds, by label:
 * `pluginScore('civil', 'toxicity', {attributes: ['insult'], threshold: 0.5})`. `scorer` is the
 * name the plugin's manifest gives it, so any text where `score` takes only a built-in name; `vc
 * check` holds the entry's keys to the plugin's schema (V2328). */
export const pluginScore = (label: string, scorer: string, entry: PluginScoreEntry = {}): Check =>
  new Check(['scores', label], { scorer, ...entry }, captureSite());

/** A `judge` entry's keys, without its `scorer`. */
export type JudgeEntry = Omit<Extract<ScoreEntry, { readonly scorer: 'judge' }>, 'scorer'>;
/** An `embedding` entry's keys, without its `scorer`. */
export type EmbeddingEntry = Omit<Extract<ScoreEntry, { readonly scorer: 'embedding' }>, 'scorer'>;

/** A model's grade of the answer, by label:
 * `judge('grounded', {judge: 'judges#strict', rubric: 'faithfulness', threshold: 1})`. */
export const judge = (label: string, entry: JudgeEntry): Check =>
  new Check(['scores', label], { scorer: 'judge', ...entry }, captureSite());

/** The answer's cosine similarity to `expected` through an embeddings api, by label:
 * `embedding('close', {api: 'embeddings#small', expected: 'Refunds take 5 days.', threshold: 0.85})`. */
export const embedding = (label: string, entry: EmbeddingEntry): Check =>
  new Check(['scores', label], { scorer: 'embedding', ...entry }, captureSite());
