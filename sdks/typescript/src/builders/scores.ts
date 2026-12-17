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
    | { readonly scorer: 'choice'; readonly value: Valueish; readonly options?: Texts }
  );

/** A built-in scorer, as an entry's `scorer` names it. */
export type Scorer = ScoreEntry['scorer'];

/** A score for a model's answer, by label: `score('cites', {scorer: 'match', value: 'refund', threshold: 1})`. */
export const score = (label: string, entry: ScoreEntry): Check =>
  new Check(['scores', label], entry, captureSite());
