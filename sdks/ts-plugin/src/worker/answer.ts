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

type Json = Record<string, unknown>;

const isObject = (value: unknown): value is Json =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

/** A shape mismatch in the child's answer. */
class Mismatch extends Error {}

const text = (value: unknown, what: string): string => {
  if (typeof value !== 'string') throw new Mismatch(`${what} is not text`);
  return value;
};

/** An optional array of `what`, each read by `each`; missing is empty. */
function list<T>(value: unknown, what: string, each: (item: unknown) => T): T[] {
  if (value === undefined) return [];
  if (!Array.isArray(value)) throw new Mismatch(`${what} is not a list`);
  return value.map(each);
}

function place(value: unknown, what: string): Place | undefined {
  if (value === undefined) return undefined;
  const fine =
    isObject(value) &&
    typeof value['file'] === 'string' &&
    Number.isInteger(value['line']) &&
    Number.isInteger(value['column']);
  if (!fine) throw new Mismatch(`${what} is not a place`);
  return {
    file: value['file'] as string,
    line: value['line'] as number,
    column: value['column'] as number,
  };
}

function label(value: unknown): AnswerLabel {
  if (!isObject(value)) throw new Mismatch('a label is not an object');
  const at = place(value['at'], 'a label `at`');
  const site = place(value['site'], 'a label `site`');
  return {
    text: text(value['text'] ?? '', 'a label'),
    ...(at ? { at } : {}),
    ...(site ? { site } : {}),
  };
}

function fix(value: unknown): AnswerFix {
  if (!isObject(value)) throw new Mismatch('a fix is not an object');
  const edits = list(value['edits'], 'fix edits', (edit) => {
    if (!isObject(edit)) throw new Mismatch('an edit is not an object');
    return { from: text(edit['from'], 'an edit `from`'), to: text(edit['to'], 'an edit `to`') };
  });
  return { title: text(value['title'], 'a fix title'), certain: value['certain'] === true, edits };
}

const SEVERITIES: readonly string[] = ['error', 'warning', 'info'];

function diagnostic(value: unknown): AnswerDiagnostic {
  if (!isObject(value)) throw new Mismatch('a diagnostic is not an object');
  const severity = text(value['severity'], 'a severity');
  if (!SEVERITIES.includes(severity)) throw new Mismatch(`severity ${severity} is unknown`);
  const at = place(value['at'], '`at`');
  const site = place(value['site'], '`site`');
  const lines = (key: string) => list(value[key], key, (line) => text(line, `a ${key} line`));
  return {
    code: text(value['code'], 'a code'),
    severity: severity as Severity,
    message: text(value['message'], 'a message'),
    text: text(value['text'] ?? '', 'a label text'),
    ...(at ? { at } : {}),
    ...(site ? { site } : {}),
    secondary: list(value['secondary'], 'secondary', label),
    notes: lines('notes'),
    help: lines('help'),
    fixes: list(value['fixes'], 'fixes', fix),
  };
}

/**
 * The child's answer, checked (D1871): lists an older or newer SDK leaves out are empty, and any
 * other mismatch is a failed check, never a throw where the answer is shown.
 */
export function answerOf(value: unknown, root: string): Answer {
  try {
    if (!isObject(value)) throw new Mismatch('the answer is not an object');
    if (typeof value['error'] === 'string') return { root, error: value['error'] };
    return { root, diagnostics: list(value['diagnostics'] ?? null, 'diagnostics', diagnostic) };
  } catch (error) {
    if (!(error instanceof Mismatch)) throw error;
    return {
      root,
      error: `vibranium-sdk diagnose answered in a shape this plugin does not read: ${error.message}`,
    };
  }
}
