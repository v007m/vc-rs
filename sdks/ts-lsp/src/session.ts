import { fileURLToPath, pathToFileURL } from 'node:url';
import type TS from 'typescript';
import {
  type CodeAction,
  CodeActionKind,
  type Diagnostic,
  type DiagnosticRelatedInformation,
  DiagnosticSeverity,
  type Range,
} from 'vscode-languageserver';
import { TextDocument } from 'vscode-languageserver-textdocument';
import {
  type Answer,
  type AnswerDiagnostic,
  BASE_CODE,
  type Buffers,
  CODE_TEST,
  DiagnoseWorker,
  type Landed,
  Paths,
  type RunChild,
  SCRIPT,
  type Shown,
  type Span,
  literalFix,
  rebased,
  sdkScript,
  checked,
  loadNote,
  shownByFile,
  stales,
  ChangeGate,
} from '@v007m/vibranium-ts-plugin/worker';

/** Where the session sends what it finds. */
export interface Sink {
  publish(uri: string, diagnostics: Diagnostic[]): void;
  log(line: string): void;
}

/** What a session runs checks with, once the server has found it. */
export interface SessionSetup {
  readonly root: string;
  readonly node: string | undefined;
  readonly debounce?: number;
  readonly run?: RunChild;
  readonly windows?: boolean;
  /** How long after a check a change on disk is still taken as the check's own (D1872). */
  readonly quietMs?: number;
  /**
   * The nearest project root of a file, in any path form (`\` or `/`, any case on Windows), so
   * a nested project's files stay its own session's. Every file under the root is ours when left
   * out.
   */
  readonly rootOf?: (path: string) => string | undefined;
}

const SEVERITY = {
  error: DiagnosticSeverity.Error,
  warning: DiagnosticSeverity.Warning,
  info: DiagnosticSeverity.Information,
} as const;

const NO_NODE =
  'vc diagnostics need Node 22.18 or later: set the "node" initialization option to one, or put one on PATH';

const EMPTY: Landed = { shown: new Map(), texts: new Map() };
const ORIGIN = { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } };

/** One open document. */
interface Doc {
  readonly uri: string;
  readonly path: string;
  readonly text: string;
}

/**
 * The vc diagnostics of one workspace over LSP (D1880): the open documents, what the last check
 * landed, and the same worker, placing, codes and quick fixes as the tsserver plugin.
 */
export class Session {
  readonly #ts: typeof TS;
  readonly #paths: Paths;
  readonly #sink: Sink;
  readonly #docs = new Map<string, Doc>();
  readonly #worker: DiagnoseWorker | undefined;
  readonly #gate: ChangeGate;
  readonly #rootOf: ((path: string) => string | undefined) | undefined;
  #landed = EMPTY;
  /** The note each open code module shows: a failed check, or a module that failed to load. */
  #notice: string | undefined;
  readonly #published = new Set<string>();
  /** Each landed key's path in its own case, as keys fold case on Windows: URIs come from it. */
  readonly #names = new Map<string, string>();

  constructor(ts: typeof TS, setup: SessionSetup, sink: Sink) {
    this.#ts = ts;
    this.#sink = sink;
    const { root, node, debounce, run, windows } = setup;
    this.#paths = new Paths(root, windows === undefined ? {} : { windows });
    this.#gate = new ChangeGate(setup.quietMs ?? 1_000);
    this.#rootOf = setup.rootOf;
    this.#worker =
      node === undefined
        ? undefined
        : new DiagnoseWorker(
            { node, root, script: () => sdkScript(root), debounceMs: debounce, run },
            () => this.#collect(),
            (answer, buffers) => this.#land(answer, buffers),
          );
  }

  /** A document opened or edited: check after the pause, and keep landed spans on their calls. */
  updated(uri: string, text: string): void {
    const path = pathOf(uri);
    const skipped =
      path === undefined ||
      !this.#paths.ours(path) ||
      !SCRIPT.test(path) ||
      path.endsWith('.d.ts') ||
      !this.#owns(path);
    if (skipped) return;
    const key = this.#paths.key(path);
    this.#docs.set(key, { uri, path, text });
    if (this.#worker) this.#worker.request();
    if (!this.#worker || this.#notice !== undefined || this.#landed.shown.has(key)) {
      this.#publish(key, uri);
    }
  }

  /** Publishes a file's diagnostics now, and remembers it while any are up, to clear later. */
  #publish(key: string, uri: string = this.#uriOf(key)): void {
    const diagnostics = this.#diagnostics(key);
    if (diagnostics.length > 0) this.#published.add(key);
    else this.#published.delete(key);
    this.#sink.publish(uri, diagnostics);
  }

  /** A watched file changed on disk: check again when it can change what a check finds. */
  changed(uri: string): void {
    const path = pathOf(uri);
    if (path === undefined || !this.#owns(path)) return;
    const open = this.#docs.has(this.#paths.key(path));
    if (stales(this.#paths.project(path), open) && this.#gate.passes(path)) {
      this.#worker?.request();
    }
  }

  /**
   * A project root appeared or went (`vc init` in a subfolder): drops the documents and published
   * files that are now another session's, clearing what this session showed on them first.
   */
  regrouped(): void {
    let dropped = false;
    for (const key of new Set([...this.#published, ...this.#docs.keys()])) {
      if (this.#owns(this.#pathOf(key))) continue;
      const uri = this.#uriOf(key);
      dropped = this.#docs.delete(key) || dropped;
      this.#published.delete(key);
      this.#sink.publish(uri, []);
    }
    if (dropped) this.#worker?.request();
  }

  /** A document closed: its unsaved text stops counting, so check again with the file on disk. */
  closed(uri: string): void {
    const path = pathOf(uri);
    if (path === undefined || !this.#docs.delete(this.#paths.key(path))) return;
    this.#names.set(this.#paths.key(path), path);
    this.#publish(this.#paths.key(path), uri);
    this.#worker?.request();
  }

  dispose(): void {
    this.#worker?.dispose();
  }

  /** Every open document under the root; none while a code module will not parse. */
  #collect(): Buffers | undefined {
    const open = [...this.#docs.values()];
    const parses = (doc: Doc) =>
      (
        this.#ts.transpileModule(doc.text, { fileName: doc.path, reportDiagnostics: true })
          .diagnostics ?? []
      ).length === 0;
    if (open.some((doc) => CODE_TEST.test(doc.path) && !parses(doc))) return undefined;
    this.#gate.started();
    return Object.fromEntries(open.map((doc) => [this.#paths.project(doc.path), doc.text]));
  }

  /**
   * Takes a check's answer; a failed check clears the results, and it or a module that failed to
   * load puts one note on each open code module.
   */
  #land(given: Answer, buffers: Buffers): void {
    this.#gate.ended();
    const answer = checked(given);
    if ('error' in answer) {
      this.#sink.log(answer.error);
      this.#notice = `vc diagnostics failed: ${answer.error.split('\n')[0] ?? answer.error}`;
      this.#landed = EMPTY;
    } else {
      this.#notice = loadNote(answer, this.#paths);
      this.#landed = shownByFile(this.#ts, answer.diagnostics, { paths: this.#paths, buffers });
      this.#name(answer.diagnostics);
    }
    const keys = new Set([...this.#published, ...this.#landed.shown.keys(), ...this.#docs.keys()]);
    // A nested project's files are its own session's to publish, though this check found them.
    for (const key of keys) {
      if (this.#owns(this.#pathOf(key))) this.#publish(key);
    }
  }

  /** Keeps the own-case path of every file a check's diagnostics name, under the editor's root. */
  #name(diagnostics: readonly AnswerDiagnostic[]): void {
    const places = diagnostics.flatMap((found) => [
      found.site,
      ...found.secondary.map((label) => label.site),
    ]);
    for (const place of places) {
      if (place === undefined || !this.#paths.ours(place.file)) continue;
      const path = this.#paths.under(this.#paths.project(place.file));
      this.#names.set(this.#paths.key(path), path);
    }
  }

  /** Whether a file's nearest root is this session's, compared folded (`c:/` and `C:\` alike). */
  #owns(path: string): boolean {
    if (this.#rootOf === undefined) return true;
    const found = this.#rootOf(path);
    return found !== undefined && this.#paths.key(found) === this.#paths.key(this.#paths.root);
  }

  /** A key's path: the client's for an open document, else the path in its own case. */
  #pathOf(key: string): string {
    return this.#docs.get(key)?.path ?? this.#names.get(key) ?? key;
  }

  #uriOf(key: string): string {
    return this.#docs.get(key)?.uri ?? pathToFileURL(this.#names.get(key) ?? key).href;
  }

  #note(message: string): Diagnostic {
    return {
      range: ORIGIN,
      severity: DiagnosticSeverity.Information,
      code: BASE_CODE,
      source: 'vc',
      message,
    };
  }

  /** A file's diagnostics now: the landed ones, or one note when there can be none. */
  #diagnostics(key: string): Diagnostic[] {
    const own = CODE_TEST.test(key) && this.#docs.has(key);
    if (!this.#worker) return own ? [this.#note(NO_NODE)] : [];
    const notes = own && this.#notice !== undefined ? [this.#note(this.#notice)] : [];
    const shown = (this.#landed.shown.get(key) ?? []).map((found) =>
      this.#diagnosticOf(key, found),
    );
    return [...notes, ...shown];
  }

  /** A span of the text the check read, as a range of the text the editor holds now. */
  #range(key: string, span: Span): Range | undefined {
    const text = this.#docs.get(key)?.text ?? this.#landed.texts.get(key);
    if (text === undefined) return undefined;
    const doc = TextDocument.create('', 'typescript', 0, text);
    const at = rebased(span, this.#landed.texts.get(key), text);
    return { start: doc.positionAt(at.start), end: doc.positionAt(at.start + at.length) };
  }

  #diagnosticOf(key: string, shown: Shown): Diagnostic {
    const related: DiagnosticRelatedInformation[] = [];
    const elsewhere: string[] = [];
    for (const label of shown.related) {
      const range = this.#range(label.file, label);
      const location = { uri: this.#uriOf(label.file), range: range ?? ORIGIN };
      if (range) related.push({ location, message: label.text });
      else elsewhere.push(`${label.text} (in ${label.where})`);
    }
    return {
      range: this.#range(key, shown) ?? ORIGIN,
      severity: SEVERITY[shown.severity],
      code: shown.code,
      source: 'vc',
      message: [shown.message, ...elsewhere].join('\n'),
      ...(related.length > 0 ? { relatedInformation: related } : {}),
    };
  }

  /** The literal quick fixes of the landed diagnostics that touch `range` (D1875). */
  codeActions(uri: string, range: Range): CodeAction[] {
    const path = pathOf(uri);
    const key = path === undefined ? undefined : this.#paths.key(path);
    const text = key === undefined ? undefined : this.#docs.get(key)?.text;
    if (key === undefined || text === undefined) return [];
    const doc = TextDocument.create(uri, 'typescript', 0, text);
    const source = this.#ts.createSourceFile(key, text, this.#ts.ScriptTarget.Latest, true);
    const [from, to] = [doc.offsetAt(range.start), doc.offsetAt(range.end)];
    const rangeOf = (start: number, length: number): Range => ({
      start: doc.positionAt(start),
      end: doc.positionAt(start + length),
    });
    return (this.#landed.shown.get(key) ?? []).flatMap((shown) => {
      const span = rebased(shown, this.#landed.texts.get(key), text);
      if (from > span.start + span.length || to < span.start) return [];
      const diagnostics = [this.#diagnosticOf(key, shown)];
      return shown.fixes.flatMap((fix): CodeAction[] => {
        const edits = literalFix(this.#ts, source, span.start, fix);
        if (!edits) return [];
        const changes = edits.map((edit) => ({
          range: rangeOf(edit.start, edit.length),
          newText: edit.newText,
        }));
        const kind = CodeActionKind.QuickFix;
        return [
          { title: `vc: ${fix.title}`, kind, diagnostics, edit: { changes: { [uri]: changes } } },
        ];
      });
    });
  }
}

/** A `file:` URI's path. */
function pathOf(uri: string): string | undefined {
  return uri.startsWith('file:') ? fileURLToPath(uri) : undefined;
}
