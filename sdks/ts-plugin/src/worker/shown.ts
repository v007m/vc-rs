import { readFileSync } from 'node:fs';
import type TS from 'typescript';
import {
  type Answer,
  type AnswerDiagnostic,
  type AnswerFix,
  type AnswerLabel,
  type Buffers,
  type Place,
  type Severity,
} from './answer.js';
import { type Paths, slashed } from './paths.js';

/** A range of a file's text, in UTF-16 units. */
export interface Span {
  readonly start: number;
  readonly length: number;
}

/** A secondary label in a code file. */
export interface ShownRelated extends Span {
  readonly file: string;
  readonly text: string;
  /** `path:line:col`, for an editor that has not got the file. */
  readonly where: string;
}

/** A diagnostic placed in the text its check read, ready for any editor (D1873, D1874). */
export interface Shown extends Span {
  readonly code: number;
  readonly severity: Severity;
  readonly message: string;
  readonly related: readonly ShownRelated[];
  readonly fixes: readonly AnswerFix[];
}

/** The code of a `load` error; a V-code adds its number (V2001 is 902001). */
export const BASE_CODE = 900_000;

export const codeOf = (code: string): number =>
  /^V\d{4}$/.test(code) ? BASE_CODE + Number(code.slice(1)) : BASE_CODE;

/** The offset of a 1-based line and column (UTF-16 units, as V8 counts them), kept in the line. */
function offsetOf(file: TS.SourceFile, line: number, column: number): number {
  const starts = file.getLineStarts();
  const start = starts[line - 1];
  if (start === undefined) return file.text.length;
  return Math.min(start + Math.max(column - 1, 0), starts[line] ?? file.text.length);
}

/** The innermost node whose text holds `offset`. */
function nodeAt(ts: typeof TS, file: TS.SourceFile, offset: number): TS.Node | undefined {
  let found: TS.Node | undefined;
  const visit = (node: TS.Node): undefined => {
    if (offset < node.getStart(file) || offset >= node.end) return undefined;
    found = node;
    return ts.forEachChild(node, visit);
  };
  ts.forEachChild(file, visit);
  return found;
}

/** The call `name` names: `name(…)` or `x.name(…)`. */
function callOf(ts: typeof TS, name: TS.Identifier): TS.CallExpression | undefined {
  const parent = name.parent;
  if (ts.isCallExpression(parent) && parent.expression === name) return parent;
  const named = ts.isPropertyAccessExpression(parent) && parent.name === name;
  const call = named ? parent.parent : undefined;
  return call && ts.isCallExpression(call) && call.expression === parent ? call : undefined;
}

/** A builder call's name and, when the name calls, the call. */
export interface FoundCall {
  readonly name: TS.Node;
  readonly call: TS.CallExpression | undefined;
}

/** The builder call whose name starts at, or holds, `offset`. */
export function callAtOffset(
  ts: typeof TS,
  file: TS.SourceFile,
  offset: number,
): FoundCall | undefined {
  const name = nodeAt(ts, file, offset);
  if (!name || !ts.isIdentifier(name)) return undefined;
  return { name, call: callOf(ts, name) };
}

/** The builder call at a site. */
export function callAt(
  ts: typeof TS,
  file: TS.SourceFile,
  site: Pick<Place, 'line' | 'column'>,
): FoundCall | undefined {
  return callAtOffset(ts, file, offsetOf(file, site.line, site.column));
}

/**
 * The underline at a site (D1873): from the call's name to the end of its arguments when the call
 * is on one line, else the name; an empty span where no call is named.
 */
export function spanAt(ts: typeof TS, file: TS.SourceFile, site: Place): Span {
  const found = callAt(ts, file, site);
  if (!found) return { start: offsetOf(file, site.line, site.column), length: 0 };
  const start = found.name.getStart(file);
  const lineOf = (offset: number) => file.getLineAndCharacterOfPosition(offset).line;
  const end =
    found.call && lineOf(found.call.end) === lineOf(start) ? found.call.end : found.name.end;
  return { start, length: end - start };
}

const placeText = (at: Place): string => `${at.file}:${at.line}:${at.column}`;

/** `V2001 <message>`, then the label, the labels outside code files, help and notes (D1874). */
export function messageOf(item: AnswerDiagnostic): string {
  const elsewhere = (label: AnswerLabel) =>
    label.at ? `${label.text} (in ${placeText(label.at)})` : label.text;
  return [
    item.code === 'load' ? item.message : `${item.code} ${item.message}`,
    ...(item.text ? [item.text] : []),
    ...item.secondary.filter((label) => !label.site).map(elsewhere),
    ...item.help.map((line) => `help: ${line}`),
    ...item.notes.map((line) => `note: ${line}`),
  ].join('\n');
}

/** Reads a file the check read from disk; `undefined` when it is gone. */
const fromDisk = (file: string): string | undefined => {
  try {
    return readFileSync(file, 'utf8');
  } catch {
    return undefined;
  }
};

/** What a check landed: each file's diagnostics, and the texts it placed them in. */
export interface Landed {
  readonly shown: ReadonlyMap<string, readonly Shown[]>;
  readonly texts: ReadonlyMap<string, string>;
}

/**
 * Each diagnostic with a site, placed in the text its check read: the buffer it sent, else the
 * file on disk; keyed by the site file's key (`Paths.key`). Those with no site are `vc check`'s.
 */
export function shownByFile(
  ts: typeof TS,
  diagnostics: readonly AnswerDiagnostic[],
  check: { readonly paths: Paths; readonly buffers: Buffers },
  read: (file: string) => string | undefined = fromDisk,
): Landed {
  const { paths, buffers } = check;
  const sent = new Map(
    Object.entries(buffers).map(([path, text]) => [paths.key(paths.under(path)), text]),
  );
  const sources = new Map<string, TS.SourceFile | undefined>();
  const sourceOf = (file: string): TS.SourceFile | undefined => {
    const key = paths.key(file);
    if (!sources.has(key)) {
      const text = sent.get(key) ?? read(file);
      const parsed =
        text === undefined
          ? undefined
          : ts.createSourceFile(key, text, ts.ScriptTarget.Latest, true);
      sources.set(key, parsed);
    }
    return sources.get(key);
  };
  const shown = new Map<string, Shown[]>();
  for (const item of diagnostics) {
    const file = item.site && sourceOf(item.site.file);
    if (!item.site || !file) continue;
    const related = item.secondary.flatMap((label) => {
      const other = label.site && sourceOf(label.site.file);
      if (!label.site || !other) return [];
      const where = placeText({ ...label.site, file: slashed(label.site.file) });
      return [{ file: other.fileName, ...spanAt(ts, other, label.site), text: label.text, where }];
    });
    const placed = { ...spanAt(ts, file, item.site), code: codeOf(item.code), related };
    const entry = {
      ...placed,
      severity: item.severity,
      message: messageOf(item),
      fixes: item.fixes,
    };
    shown.set(file.fileName, [...(shown.get(file.fileName) ?? []), entry]);
  }
  const texts = new Map<string, string>();
  for (const [file, source] of sources) if (source) texts.set(file, source.text);
  return { shown, texts };
}

/**
 * A span of the text a check read, moved into the text the editor holds now: past the edited
 * region by the edit's length, to its start inside it, so a result stays on its call until the
 * next check replaces it (D1873).
 */
export function rebased(span: Span, before: string | undefined, after: string): Span {
  if (before === undefined || before === after) {
    const start = Math.min(span.start, after.length);
    return { start, length: Math.min(span.length, after.length - start) };
  }
  const most = Math.min(before.length, after.length);
  let prefix = 0;
  while (prefix < most && before.charCodeAt(prefix) === after.charCodeAt(prefix)) prefix += 1;
  let suffix = 0;
  const tail = (text: string) => text.charCodeAt(text.length - 1 - suffix);
  while (suffix < most - prefix && tail(before) === tail(after)) suffix += 1;
  const moved = (offset: number) =>
    offset <= prefix
      ? offset
      : offset >= before.length - suffix
        ? offset + after.length - before.length
        : prefix;
  const start = moved(span.start);
  return { start, length: Math.max(0, moved(span.start + span.length) - start) };
}

/**
 * A check's answer as shown (D1871): a `load` diagnostic with no place to show it is a failed
 * check, never an empty result.
 */
export function checked(answer: Answer): Answer {
  if ('error' in answer) return answer;
  const lost = answer.diagnostics.find((found) => found.code === 'load' && !found.site);
  return lost ? { root: answer.root, error: `nothing compiled: ${lost.message}` } : answer;
}

/**
 * The note each open code module shows when a module failed to load, as nothing compiled then
 * and the load error shows only in a file that may be closed (D1871).
 */
export function loadNote(answer: Answer, paths: Paths): string | undefined {
  if ('error' in answer) return undefined;
  const load = answer.diagnostics.find((found) => found.code === 'load' && found.site);
  if (!load?.site) return undefined;
  const where = `${paths.project(load.site.file)}:${load.site.line}`;
  return `vc diagnostics: nothing compiled \u2014 ${where} failed to load: ${load.message}`;
}
