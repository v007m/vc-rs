import { isAbsolute, relative, sep } from 'node:path';
import { type CallSite } from '../builders/site.js';
import { type SourceMap } from '../yaml/sourcemap.js';
import {
  type DiagnosticJson,
  type FixJson,
  type LabelJson,
} from '../gen/vibranium/engine/v1/engine_pb.js';

export type Severity = 'error' | 'warning' | 'info';

/** A place in a file, 1-based. */
export interface Location {
  readonly file: string;
  readonly line: number;
  readonly column: number;
}

/** One change to a file's text, by byte offsets, in the file the engine compiled. */
export interface TextEdit {
  readonly file: string;
  readonly start: number;
  readonly end: number;
  readonly newText: string;
}

export interface Fix {
  readonly title: string;
  /** Safe to apply without asking, as `vc check --fix` would. */
  readonly certain: boolean;
  readonly edits: readonly TextEdit[];
}

/** A note on another place the diagnostic involves. */
export interface Label {
  readonly at?: Location | undefined;
  /** The builder call that wrote that place, when it is in a code file. */
  readonly site?: CallSite | undefined;
  readonly text: string;
}

/**
 * A compiler diagnostic, with the same code, help and fixes `vc check` gives. When it points into a
 * file a builder wrote, `site` is the builder call that wrote the node, and `at` is the place in
 * the YAML the engine compiled.
 */
export interface Diagnostic {
  readonly code: string;
  readonly severity: Severity;
  readonly message: string;
  /** Where the engine reported it: a YAML file on disk, or the overlay a builder wrote. */
  readonly at?: Location | undefined;
  /** The builder call that wrote the node `at` points to. */
  readonly site?: CallSite | undefined;
  readonly text: string;
  readonly secondary: readonly Label[];
  readonly notes: readonly string[];
  readonly help: readonly string[];
  readonly fixes: readonly Fix[];
}

/** The source maps of the overlays one compile sent, by overlay path. */
export type Overlays = ReadonlyMap<string, SourceMap>;

const SEVERITY: Record<string, Severity> = {
  SEVERITY_ERROR: 'error',
  SEVERITY_WARNING: 'warning',
  SEVERITY_INFO: 'info',
};

function label(json: LabelJson | undefined, overlays: Overlays): Label {
  const span = json?.span;
  if (!span?.file) return { text: json?.text ?? '' };
  const at = { file: span.file, line: span.startLine ?? 1, column: span.startColumn ?? 1 };
  const site = overlays.get(span.file)?.siteAt(at.line, at.column);
  return { at, site, text: json?.text ?? '' };
}

function fix(json: FixJson): Fix {
  return {
    title: json.title ?? '',
    certain: json.certain ?? false,
    edits: (json.edits ?? []).map((edit) => ({
      file: edit.file ?? '',
      start: edit.start ?? 0,
      end: edit.end ?? 0,
      newText: edit.newText ?? '',
    })),
  };
}

/** A diagnostic from the engine, mapped back to the builder calls that wrote its nodes. */
export function mapDiagnostic(json: DiagnosticJson, overlays: Overlays): Diagnostic {
  const primary = label(json.primary, overlays);
  return {
    code: json.code ?? '',
    severity: SEVERITY[json.severity ?? ''] ?? 'error',
    message: json.message ?? '',
    at: primary.at,
    site: primary.site,
    text: primary.text,
    secondary: (json.secondary ?? []).map((item) => label(item, overlays)),
    notes: json.notes ?? [],
    help: json.help ?? [],
    fixes: (json.fixes ?? []).map(fix),
  };
}

/** A builder call site relative to the working directory when it is under it; engine spans are project paths. */
function place(loc: Location, from: string): string {
  const near = isAbsolute(loc.file) ? relative(from, loc.file) : '';
  const file =
    near && !near.startsWith('..') && !isAbsolute(near) ? near.split(sep).join('/') : loc.file;
  return `${file}:${loc.line}:${loc.column}`;
}

/**
 * `vc check`'s layout: the code and message, where, then its labels, notes and help. Paths under
 * `from` (the current folder when left out) are written relative to it.
 */
export function formatDiagnostic(diagnostic: Diagnostic, from = process.cwd()): string {
  const lines = [`${diagnostic.severity}[${diagnostic.code}]: ${diagnostic.message}`];
  if (diagnostic.site) lines.push(`  --> ${place(diagnostic.site, from)}`);
  if (diagnostic.at)
    lines.push(
      `  ${diagnostic.site ? '(in' : '-->'} ${place(diagnostic.at, from)}${diagnostic.site ? ')' : ''}`,
    );
  if (diagnostic.text) lines.push(`   = ${diagnostic.text}`);
  for (const item of diagnostic.secondary) {
    const where = item.site ?? item.at;
    lines.push(`   = ${where ? `${place(where, from)}: ` : ''}${item.text}`);
  }
  for (const note of diagnostic.notes) lines.push(`   = note: ${note}`);
  for (const help of diagnostic.help) lines.push(`   = help: ${help}`);
  for (const item of diagnostic.fixes) lines.push(`   = fix: ${item.title}`);
  return lines.join('\n');
}

/** A compile with errors: the program was not built. */
export class CompileError extends Error {
  override readonly name = 'CompileError';

  constructor(readonly diagnostics: readonly Diagnostic[]) {
    const errors = diagnostics.filter((item) => item.severity === 'error');
    super(
      `the project has ${errors.length} error${errors.length === 1 ? '' : 's'}:\n` +
        errors.map((item) => formatDiagnostic(item)).join('\n\n'),
    );
  }
}
