/** A place in a file as the SDK gives it: absolute for a site, a project path for `at`; 1-based. */
export interface Place {
  readonly file: string;
  readonly line: number;
  readonly column: number;
}

/** A note on another place a diagnostic involves. */
export interface AnswerLabel {
  readonly text: string;
  readonly at?: Place;
  readonly site?: Place;
}

/** A certain fix's edit as the YAML string scalar it replaces and the one it writes. */
export interface ScalarEdit {
  readonly from: string;
  readonly to: string;
}

export interface AnswerFix {
  readonly title: string;
  readonly certain: boolean;
  /** Empty when an edit is not a whole string scalar. */
  readonly edits: readonly ScalarEdit[];
}

export type Severity = 'error' | 'warning' | 'info';

/** One diagnostic of `vibranium-sdk diagnose` (D1871); `code` is `load` for a module that throws. */
export interface AnswerDiagnostic {
  readonly code: string;
  readonly severity: Severity;
  readonly message: string;
  readonly text: string;
  readonly at?: Place;
  readonly site?: Place;
  readonly secondary: readonly AnswerLabel[];
  readonly notes: readonly string[];
  readonly help: readonly string[];
  readonly fixes: readonly AnswerFix[];
}

/** What `vibranium-sdk diagnose` answers. */
export type Answer =
  | { readonly root: string; readonly diagnostics: readonly AnswerDiagnostic[] }
  | { readonly root: string; readonly error: string };

/** The line `vibranium-sdk diagnose` prints its answer on. */
export const DIAGNOSED = 'vibranium-diagnostics ';

/** The editor's texts a check sends, by project path. */
export type Buffers = Readonly<Record<string, string>>;

/** A code test module: `*.vc.ts`, `.mts`, `.cts`, `.js`, `.mjs` or `.cjs` (D335). */
export const CODE_TEST = /\.vc\.[cm]?[jt]s$/;

/** A file a check may load: TypeScript or JavaScript. */
export const SCRIPT = /\.[cm]?[jt]sx?$/;
