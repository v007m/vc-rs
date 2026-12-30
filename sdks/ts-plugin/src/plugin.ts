import { resolve } from 'node:path';
import type TS from 'typescript';
import {
  type Answer,
  BASE_CODE,
  type Buffers,
  CODE_TEST,
  DiagnoseWorker,
  type Landed,
  type NodeHost,
  Paths,
  type RunChild,
  SCRIPT,
  type Shown,
  chooseNode,
  literalFix,
  projectRoot,
  rebased,
  sdkScript,
  checked,
  loadNote,
  shownByFile,
  stales,
  ChangeGate,
} from './worker/index.js';

/** The plugin's entry in tsconfig's `compilerOptions.plugins` (D1872, D1876, D1877). */
export interface PluginConfig {
  readonly enabled?: boolean;
  readonly node?: string;
  readonly debounce?: number;
}

/**
 * What tests swap: the child run, what the Node choice sees, the platform's paths, how long after
 * a failed check a diagnostics request checks again, and the quiet window after a check.
 */
export interface Seams {
  readonly run?: RunChild;
  readonly host?: NodeHost;
  readonly windows?: boolean;
  readonly retryMs?: number;
  readonly quietMs?: number;
}

/** How long after a check a change on disk is still taken as the check's own (D1872). */
const QUIET_MS = 1_000;

/** How long after a failed check a diagnostics request checks again (D1872). */
const RETRY_MS = 5_000;

const NO_NODE =
  'vc diagnostics need Node 22.18 or later: set the plugin\'s "node" option to one, or put one on PATH';

const EMPTY: Landed = { shown: new Map(), texts: new Map() };

/** Where the plugin runs checks from, once it has found them. */
interface Setup {
  readonly root: string;
  readonly node: string | undefined;
  readonly debounce: number | undefined;
  readonly seams: Seams;
}

/**
 * The vc diagnostics of one project root, shared by every tsserver project under it (D1872): one
 * worker, the open files of all of them as buffers, and what the last check landed.
 */
class RootChecks {
  readonly paths: Paths;
  readonly projects = new Set<TS.server.Project>();
  readonly #ts: typeof TS;
  readonly #service: TS.server.ProjectService;
  readonly #versions = new Map<string, string>();
  #worker: DiagnoseWorker | undefined;
  /** The setup the worker was built with: a later tsconfig's `node` or `debounce` rebuilds it. */
  #built: Setup;
  #landed = EMPTY;
  /** The note each code module shows: a failed check, or a module that failed to load. */
  #notice: string | undefined;
  /** When the last check failed; a diagnostics request a while later checks again. */
  #failedAt: number | undefined;
  readonly #retryMs: number;
  #watch: TS.FileWatcher | undefined;
  readonly #gate: ChangeGate;

  constructor(ts: typeof TS, service: TS.server.ProjectService, setup: Setup) {
    this.#ts = ts;
    this.#service = service;
    this.paths = new Paths(setup.root, {
      ...(setup.seams.windows === undefined ? {} : { windows: setup.seams.windows }),
    });
    this.#retryMs = setup.seams.retryMs ?? RETRY_MS;
    this.#gate = new ChangeGate(setup.seams.quietMs ?? QUIET_MS);
    this.#built = setup;
    this.#build(setup);
  }

  /** The worker of `setup` (none without a usable Node), and the root's watch once it has one. */
  #build(setup: Setup): void {
    const { root, node, debounce, seams } = setup;
    this.#built = setup;
    this.#worker =
      node === undefined
        ? undefined
        : new DiagnoseWorker(
            { node, root, script: () => sdkScript(root), debounceMs: debounce, run: seams.run },
            () => this.#collect(),
            (answer, buffers) => this.#land(answer, buffers),
          );
    this.#watch ??= this.#worker
      ? this.#service.host.watchDirectory?.(root, (file) => this.#changed(file), true)
      : undefined;
  }

  /**
   * Takes a later tsconfig's `node` and `debounce` (D1876): the last one loaded wins, so a reload
   * or a second tsconfig rebuilds the shared worker, and a Node found later ends the Node note.
   */
  reconfigure(setup: Setup): void {
    if (setup.node === this.#built.node && setup.debounce === this.#built.debounce) return;
    const pause = setup.debounce ?? 400;
    const node = setup.node ?? 'no usable Node';
    this.#service.logger.info(
      `[vibranium] vc diagnostics now run on ${node} with a ${pause} ms pause (the last tsconfig loaded wins)`,
    );
    this.#worker?.dispose();
    this.#gate.ended(); // a check the old worker was running is gone with it
    this.#build(setup);
    this.#worker?.request();
    for (const project of this.projects) project.refreshDiagnostics();
  }

  /** A file under the root changed on disk: check again when it can change what a check finds. */
  #changed(file: string): void {
    const open = this.#service.getScriptInfo(file)?.isScriptOpen() ?? false;
    if (stales(this.paths.project(file), open) && this.#gate.passes(file)) this.#worker?.request();
  }

  /** Asks for a check when `file` under the root has a new version. */
  seen(file: string, version: string): void {
    if (!this.paths.ours(file) || !SCRIPT.test(file) || file.endsWith('.d.ts')) return;
    const failedAt = this.#failedAt;
    if (failedAt !== undefined && Date.now() - failedAt >= this.#retryMs) {
      this.#failedAt = Date.now();
      this.#worker?.request();
    }
    const key = this.paths.key(file);
    if (this.#versions.get(key) === version) return;
    this.#versions.set(key, version);
    this.#worker?.request();
  }

  /** Every file open under the root, in any project; none while a code module will not parse. */
  #collect(): Buffers | undefined {
    const open = [...this.#service.openFiles.keys()].flatMap((path) => {
      const info = this.#service.getScriptInfo(path);
      const name = info?.fileName ?? '';
      if (!info || !this.paths.ours(name) || !SCRIPT.test(name) || name.endsWith('.d.ts'))
        return [];
      const snapshot = info.getSnapshot();
      return [{ name, text: snapshot.getText(0, snapshot.getLength()) }];
    });
    const parses = (name: string, text: string) =>
      (
        this.#ts.transpileModule(text, { fileName: name, reportDiagnostics: true }).diagnostics ??
        []
      ).length === 0;
    if (open.some(({ name, text }) => CODE_TEST.test(name) && !parses(name, text)))
      return undefined;
    this.#gate.started();
    return Object.fromEntries(open.map(({ name, text }) => [this.paths.project(name), text]));
  }

  /**
   * Takes a check's answer; a failed check clears the results, and it or a module that failed to
   * load puts one note on each code module.
   */
  #land(given: Answer, buffers: Buffers): void {
    this.#gate.ended();
    const answer = checked(given);
    if ('error' in answer) {
      this.#service.logger.info(`[vibranium] ${answer.error}`);
      const why = answer.error.split('\n')[0] ?? answer.error;
      this.#notice = `vc diagnostics failed: ${why} (more in the TS server log)`;
      this.#failedAt = Date.now();
      this.#landed = EMPTY;
    } else {
      this.#notice = loadNote(answer, this.paths);
      this.#failedAt = undefined;
      this.#landed = shownByFile(this.#ts, answer.diagnostics, { paths: this.paths, buffers });
    }
    for (const project of this.projects) project.refreshDiagnostics();
  }

  #note(file: TS.SourceFile, text: string): TS.Diagnostic {
    const category = this.#ts.DiagnosticCategory.Message;
    return {
      file,
      start: 0,
      length: 0,
      messageText: text,
      category,
      code: BASE_CODE,
      source: 'vc',
    };
  }

  /** The vc diagnostics of `file`, as tsserver shows them. */
  diagnosticsOf(file: TS.SourceFile, program: TS.Program | undefined): TS.Diagnostic[] {
    const own = CODE_TEST.test(file.fileName) && this.paths.ours(file.fileName);
    if (!this.#worker) return own ? [this.#note(file, NO_NODE)] : [];
    const notes = own && this.#notice !== undefined ? [this.#note(file, this.#notice)] : [];
    const landed = this.#landed;
    const target = { file, program, paths: this.paths, texts: landed.texts };
    const shown = (landed.shown.get(this.paths.key(file.fileName)) ?? []).map((found) =>
      diagnosticOf(this.#ts, target, found),
    );
    return [...notes, ...shown];
  }

  dispose(): void {
    this.#watch?.close();
    this.#worker?.dispose();
  }

  /**
   * The quick fixes of the landed diagnostics that touch `start`–`end` (D1875), of `codes` only
   * when given (a code fix request names them; a refactor request does not).
   */
  fixesAt(file: TS.SourceFile, range: Range, codes?: readonly number[]): TS.CodeFixAction[] {
    const landed = this.#landed;
    const key = this.paths.key(file.fileName);
    return (landed.shown.get(key) ?? []).flatMap((shown) => {
      const span = rebased(shown, landed.texts.get(key), file.text);
      const touches = range.start <= span.start + span.length && range.end >= span.start;
      if (!touches || (codes !== undefined && !codes.includes(shown.code))) return [];
      return shown.fixes.flatMap((fix) => {
        const edits = literalFix(this.#ts, file, span.start, fix);
        if (!edits) return [];
        const textChanges = edits.map(({ start, length, newText }) => ({
          span: { start, length },
          newText,
        }));
        const changes = [{ fileName: file.fileName, textChanges }];
        return [{ fixName: 'vibranium', description: `vc: ${fix.title}`, changes }];
      });
    });
  }
}

/** The part of a file an editor asks for quick fixes in. */
interface Range {
  readonly start: number;
  readonly end: number;
}

/** The refactor the quick fixes are also offered as (D1875). */
const REFACTOR = 'vibranium';

/** The code action kind of that refactor: VS Code shows it with its other refactors. */
const REFACTOR_KIND = 'refactor.rewrite.vibranium';

/** A position or range a refactor request names, as a range. */
const rangeOf = (at: number | TS.TextRange): Range =>
  typeof at === 'number' ? { start: at, end: at } : { start: at.pos, end: at.end };

/**
 * A quick fix's refactor action name: the fix itself (its title and where its first edit starts),
 * so a check that lands between listing and applying can never swap in another fix.
 */
const actionOf = (fix: TS.CodeFixAction): string =>
  `${fix.description}@${fix.changes[0]?.textChanges[0]?.span.start ?? -1}`;

/** Each quick fix as an action of the `vibranium` refactor, named by the fix. */
function refactorsOf(fixes: readonly TS.CodeFixAction[]): TS.ApplicableRefactorInfo[] {
  if (fixes.length === 0) return [];
  const actions = fixes.map((fix) => ({
    name: actionOf(fix),
    description: fix.description,
    kind: REFACTOR_KIND,
  }));
  return [{ name: REFACTOR, description: 'vc fixes', actions }];
}

const CATEGORY = { error: 'Error', warning: 'Warning', info: 'Message' } as const;

/** Where a shown diagnostic goes: its file, the program, and the texts its check read. */
interface Target {
  readonly file: TS.SourceFile;
  readonly program: TS.Program | undefined;
  readonly paths: Paths;
  readonly texts: ReadonlyMap<string, string>;
}

/** A shown diagnostic as tsserver's, moved into each file's current text. */
function diagnosticOf(ts: typeof TS, target: Target, shown: Shown): TS.Diagnostic {
  const { file, program, paths, texts } = target;
  const elsewhere: string[] = [];
  const related: TS.DiagnosticRelatedInformation[] = [];
  for (const label of shown.related) {
    const other = program?.getSourceFile(label.file);
    if (!other) elsewhere.push(`${label.text} (in ${label.where})`);
    else {
      const { start, length } = rebased(label, texts.get(label.file), other.text);
      const category = ts.DiagnosticCategory.Message;
      related.push({
        file: other,
        start,
        length,
        messageText: label.text,
        category,
        code: shown.code,
      });
    }
  }
  return {
    file,
    ...rebased(shown, texts.get(paths.key(file.fileName)), file.text),
    messageText: [shown.message, ...elsewhere].join('\n'),
    category: ts.DiagnosticCategory[CATEGORY[shown.severity]],
    code: shown.code,
    source: 'vc',
    ...(related.length > 0 ? { relatedInformation: related } : {}),
  };
}

/** The checks of each project root, shared by the tsserver projects under it. */
const ROOTS = new Map<string, RootChecks>();

/**
 * The project's root and Node, or why the plugin stays off (D1869). A missing SDK is no reason:
 * each check finds it again, and says so until it is installed.
 */
function setUp(info: TS.server.PluginCreateInfo, seams: Seams): Setup | string {
  const config = (info.config ?? {}) as PluginConfig;
  if (config.enabled === false) return 'off in tsconfig';
  const root = projectRoot(info.project.getCurrentDirectory());
  if (root === undefined) return 'no vibranium.config.yaml at or above the tsconfig: off';
  // A relative `node` is the tsconfig's, not tsserver's working folder's or the root's.
  const folder = info.project.getCurrentDirectory();
  const option = config.node === undefined ? undefined : resolve(folder, config.node);
  return { root, node: chooseNode(option, seams.host), debounce: config.debounce, seams };
}

/** The root's shared checks, made by the first project under it. */
function joined(ts: typeof TS, info: TS.server.PluginCreateInfo, setup: Setup): RootChecks {
  const service = info.project.projectService;
  const key = new Paths(setup.root, {
    ...(setup.seams.windows === undefined ? {} : { windows: setup.seams.windows }),
  }).key(setup.root);
  const existing = ROOTS.get(key);
  existing?.reconfigure(setup);
  const checks = existing ?? new RootChecks(ts, service, setup);
  ROOTS.set(key, checks);
  checks.projects.add(info.project);
  return checks;
}

/** Leaves the root's checks; the last project to leave stops them. */
function left(checks: RootChecks, project: TS.server.Project): void {
  checks.projects.delete(project);
  if (checks.projects.size > 0) return;
  checks.dispose();
  for (const [key, value] of ROOTS) if (value === checks) ROOTS.delete(key);
}

/**
 * Every code a vc diagnostic can show with (900000 plus V1001–V5999), all of which may carry a
 * certain fix: an editor asks for the fixable codes once, before anything lands, and caches them
 * (D1875).
 */
const FIXABLE_CODES: readonly string[] = [1, 2, 3, 4, 5].flatMap((kind) =>
  Array.from({ length: 999 }, (_, index) => String(BASE_CODE + kind * 1000 + index + 1)),
);

/** Marks a service this plugin decorated: what it wraps, its checks, and how to let go of them. */
const DECORATED = Symbol('vibranium.decorated');

/**
 * A language service as tsserver may hand it to `create` again on a tsconfig reload: one this
 * plugin already decorated, which is unwrapped first so diagnostics never double.
 */
interface Decorated extends TS.LanguageService {
  [DECORATED]?: {
    readonly inner: TS.LanguageService;
    readonly checks: RootChecks;
    /** Lets go of the checks; `leave` false when the new decoration took them over. */
    readonly release: (leave: boolean) => void;
  };
}

/**
 * The language service with vc's diagnostics added to `getSemanticDiagnostics` (D1868); the
 * service itself when the plugin stays off, with one log line saying why.
 */
export function decorate(
  ts: typeof TS,
  info: TS.server.PluginCreateInfo,
  seams: Seams = {},
): TS.LanguageService {
  const given = info.languageService as Decorated;
  const previous = given[DECORATED];
  const service = previous?.inner ?? given;
  const setup = setUp(info, seams);
  if (typeof setup === 'string') {
    previous?.release(true);
    info.project.projectService.logger.info(`[vibranium] ${setup}`);
    return service;
  }
  const checks = joined(ts, info, setup);
  previous?.release(previous.checks !== checks);
  let released = false;
  const release = (leave: boolean) => {
    if (!released && leave) left(checks, info.project);
    released = true;
  };
  const decorated: Decorated = {
    ...service,
    [DECORATED]: { inner: service, checks, release },
    getSemanticDiagnostics(fileName) {
      const found = service.getSemanticDiagnostics(fileName);
      checks.seen(fileName, info.languageServiceHost.getScriptVersion(fileName));
      const program = service.getProgram();
      const file = program?.getSourceFile(fileName);
      return file ? [...found, ...checks.diagnosticsOf(file, program)] : found;
    },
    getCodeFixesAtPosition(fileName, start, end, errorCodes, format, preferences) {
      const found = service.getCodeFixesAtPosition(
        fileName,
        start,
        end,
        errorCodes,
        format,
        preferences,
      );
      const file = service.getProgram()?.getSourceFile(fileName);
      return file ? [...found, ...checks.fixesAt(file, { start, end }, errorCodes)] : found;
    },
    getSupportedCodeFixes(fileName) {
      return [...service.getSupportedCodeFixes(fileName), ...FIXABLE_CODES];
    },
    // VS Code asks `getSupportedCodeFixes` with no file, which tsserver answers from TypeScript's
    // own list, so it never asks this plugin for a code fix: each fix is a refactor too (D1875).
    getApplicableRefactors(fileName, at, ...rest) {
      const found = service.getApplicableRefactors(fileName, at, ...rest);
      const file = service.getProgram()?.getSourceFile(fileName);
      return file ? [...found, ...refactorsOf(checks.fixesAt(file, rangeOf(at)))] : found;
    },
    getEditsForRefactor(fileName, format, at, refactor, action, ...rest) {
      const file = service.getProgram()?.getSourceFile(fileName);
      if (refactor !== REFACTOR || !file) {
        return service.getEditsForRefactor(fileName, format, at, refactor, action, ...rest);
      }
      const fix = checks.fixesAt(file, rangeOf(at)).find((found) => actionOf(found) === action);
      return fix ? { edits: [...fix.changes] } : undefined;
    },
    dispose() {
      release(true);
      service.dispose();
    },
  };
  return decorated;
}
