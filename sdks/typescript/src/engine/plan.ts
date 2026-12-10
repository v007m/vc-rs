import { type SelectionJson } from '../gen/vibranium/engine/v1/engine_pb.js';
import { type PlannedInstanceJson } from '../gen/vibranium/engine/v1/events_pb.js';
import { type Diagnostic } from './diagnostics.js';

/** What to run or plan: tests by ID, tag, path or name. */
export interface SelectOptions {
  /** Test, file or api IDs: `users.crud#getsCreatedUser`, `users.crud`, `users.crud#rejectsBadEmail:2`. */
  readonly select?: string | readonly string[];
  readonly tags?: readonly string[];
  readonly paths?: readonly string[];
  readonly grep?: string;
  readonly includeSkipped?: boolean;
}

/** One test instance of a plan: a test, or one example row or repeat of it (D1076). */
export interface PlannedInstance {
  /** Its number in the plan, as `TestFinished.instance` names it in a run of the same plan. */
  readonly instance: number;
  /** The test's full ID. */
  readonly test: string;
  /** `users.crud#rejectsBadEmail › missing @ [repeat 2]`, as the run's results label it. */
  readonly label: string;
  /** The example row, from 0, when the test has examples. */
  readonly exampleRow?: number;
  /** The repeat, from 0. */
  readonly repeatIndex: number;
}

/** `plan()`'s answer: the instances in run order, and what the compile found. */
export interface PlanResult {
  /** `4 tests (6 instances) in 2 files · …`, as `vc plan` prints it. */
  readonly line: string;
  readonly instances: readonly PlannedInstance[];
  readonly notices: readonly string[];
  readonly diagnostics: readonly Diagnostic[];
}

const list = (value: string | readonly string[] | undefined): string[] =>
  value === undefined ? [] : typeof value === 'string' ? [value] : [...value];

/** The engine's selection for `options`. */
export function selection(options: SelectOptions): SelectionJson {
  return {
    ids: list(options.select),
    tags: [...(options.tags ?? [])],
    paths: [...(options.paths ?? [])],
    ...(options.grep === undefined ? {} : { grep: options.grep }),
    includeSkipped: options.includeSkipped ?? false,
  };
}

export function plannedInstance(json: PlannedInstanceJson): PlannedInstance {
  return {
    instance: json.instance ?? 0,
    test: json.test ?? '',
    label: json.label ?? '',
    ...(json.exampleRow === undefined ? {} : { exampleRow: json.exampleRow }),
    repeatIndex: json.repeatIndex ?? 0,
  };
}
