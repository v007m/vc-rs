import { resolve, sep } from 'node:path';
import { pathToFileURL } from 'node:url';
import { type Node as YamlNode, parse, parseDocument, visit } from 'yaml';
import { type CallSite, parseFrame } from '../builders/site.js';
import { type Diagnostic, type TextEdit } from '../engine/diagnostics.js';
import { type AddedFile, Project, type ProjectOptions } from '../engine/project.js';
import { addModules } from '../runner/collect.js';
import { type Buffers, serveBuffers } from './buffers.js';

/** One edit of a certain fix, as the YAML string scalar it replaces and the one it writes. */
export interface ScalarEdit {
  readonly from: string;
  readonly to: string;
}

/** A fix as the editor gets it: `edits` is empty when an edit is not a whole string scalar. */
export interface DiagnosedFix {
  readonly title: string;
  readonly certain: boolean;
  readonly edits: readonly ScalarEdit[];
}

/** A diagnostic as `diagnose` answers it (D1871); `code` is `load` for a module that throws. */
export type Diagnosed = Omit<Diagnostic, 'fixes'> & { readonly fixes: readonly DiagnosedFix[] };

/** What `vibranium-sdk diagnose` answers: the diagnostics, or why there are none. */
export type DiagnoseAnswer =
  | { readonly root: string; readonly diagnostics: readonly Diagnosed[] }
  | { readonly root: string; readonly error: string };

/** The line `vibranium-sdk diagnose` prints its answer on. */
export const DIAGNOSED = 'vibranium-diagnostics ';

/** A UTF-8 byte offset into `text` as a UTF-16 index. */
const utf16At = (bytes: Buffer, offset: number): number =>
  bytes.subarray(0, offset).toString('utf8').length;

/** The string scalar `edit` replaces whole and the string it writes, else `undefined`. */
function scalarEdit(edit: TextEdit, added: ReadonlyMap<string, AddedFile>): ScalarEdit | undefined {
  const text = added.get(edit.file)?.text;
  const to: unknown = parse(edit.newText);
  if (text === undefined || typeof to !== 'string') return undefined;
  const bytes = Buffer.from(text, 'utf8');
  const [start, end] = [utf16At(bytes, edit.start), utf16At(bytes, edit.end)];
  let from: string | undefined;
  visit(parseDocument(text), {
    Scalar(_, node: YamlNode & { value?: unknown }) {
      if (node.range?.[0] !== start || node.range[1] !== end) return undefined;
      if (typeof node.value === 'string') from = node.value;
      return visit.BREAK;
    },
  });
  return from === undefined ? undefined : { from, to };
}

/** A diagnostic with each fix's edits as string scalars, or none when one edit is not. */
export function diagnosed(item: Diagnostic, added: ReadonlyMap<string, AddedFile>): Diagnosed {
  const fixes = item.fixes.map((fix) => {
    const edits = fix.edits.map((edit) => scalarEdit(edit, added));
    const whole = edits.every((edit): edit is ScalarEdit => edit !== undefined);
    return { title: fix.title, certain: fix.certain, edits: whole ? edits : [] };
  });
  return { ...item, fixes };
}

/** The first stack frame in the project's own code, outside `node_modules`. */
function projectFrame(root: string, error: unknown): CallSite | undefined {
  const stack = error instanceof Error ? (error.stack ?? '') : '';
  const inside = `${root}${sep}`;
  const vendored = `${sep}node_modules${sep}`;
  return stack
    .split('\n')
    .map(parseFrame)
    .find((site) => site?.file.startsWith(inside) && !site.file.includes(vendored));
}

/** A module that threw while loading, at its first frame in the project's code. */
function loadError(root: string, error: unknown): Diagnosed {
  const message = error instanceof Error ? `${error.name}: ${error.message}` : String(error);
  return {
    code: 'load',
    severity: 'error',
    message: message.split('\n')[0] ?? message,
    site: projectFrame(root, error),
    text: '',
    secondary: [],
    notes: [],
    help: [],
    fixes: [],
  };
}

/**
 * Compiles the code test modules under the root as the editor holds them (D1870): `buffers` stand
 * in for their files on disk, every module loads as `collect` loads them, and the project compiles
 * with `Project.check()`; nothing runs and nothing is written. A module that throws is the one
 * diagnostic, as the files it would build are missing from the compile.
 */
export async function diagnose(
  buffers: Buffers,
  options: Omit<ProjectOptions, 'onCallbackError'>,
): Promise<DiagnoseAnswer> {
  const root = resolve(options.root);
  serveBuffers(root, buffers);
  try {
    await using p = new Project({ ...options, root });
    try {
      await addModules(p, (module) => import(pathToFileURL(module).href));
    } catch (error) {
      return { root, diagnostics: [loadError(root, error)] };
    }
    if (p.added().size === 0) return { root, diagnostics: [] };
    const found = await p.check();
    return { root, diagnostics: found.map((item) => diagnosed(item, p.added())) };
  } catch (error) {
    return { root, error: error instanceof Error ? error.message : String(error) };
  }
}

/** The buffers in `diagnose`'s input, `{"buffers": {"<project path>": "<text>"}}`. */
function buffersIn(input: string): Buffers {
  const parsed: unknown = JSON.parse(input);
  const buffers = (parsed as { buffers?: unknown } | null)?.buffers ?? {};
  const valid =
    typeof buffers === 'object' &&
    buffers !== null &&
    Object.values(buffers).every((text) => typeof text === 'string');
  if (!valid) throw new Error('`buffers` maps project paths to texts');
  return buffers as Buffers;
}

/** What `vibranium-sdk diagnose` prints for its standard input. */
export async function diagnoseCommand(
  input: string,
  options: Omit<ProjectOptions, 'onCallbackError'>,
): Promise<string> {
  let answer: DiagnoseAnswer;
  try {
    answer = await diagnose(buffersIn(input || '{}'), options);
  } catch (error) {
    const why = error instanceof Error ? error.message : String(error);
    answer = { root: resolve(options.root), error: `bad input: ${why}` };
  }
  return `${DIAGNOSED}${JSON.stringify(answer)}`;
}

/** The standard input, read to its end. */
export async function readInput(stream: NodeJS.ReadableStream = process.stdin): Promise<string> {
  const chunks: Buffer[] = [];
  for await (const chunk of stream) chunks.push(Buffer.from(chunk as Buffer));
  return Buffer.concat(chunks).toString('utf8');
}
