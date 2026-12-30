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
  projectRoot,
  rebased,
  sdkScript,
  checked,
  loadNote,
  shownByFile,
} from './worker/index.js';

/** The plugin's entry in tsconfig's `compilerOptions.plugins` (D1872, D1876, D1877). */
export interface PluginConfig {
  readonly enabled?: boolean;
  readonly node?: string;
  readonly debounce?: number;
}

/** What tests swap: the child run, what the Node choice sees, and the platform's paths. */
export interface Seams {
  readonly run?: RunChild;
  readonly host?: NodeHost;
  readonly windows?: boolean;
}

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
  readonly #worker: DiagnoseWorker | undefined;
  #landed = EMPTY;
  /** The note each code module shows: a failed check, or a module that failed to load. */
  #notice: string | undefined;

  constructor(ts: typeof TS, service: TS.server.ProjectService, setup: Setup) {
    this.#ts = ts;
    this.#service = service;
    this.paths = new Paths(setup.root, {
      ...(setup.seams.windows === undefined ? {} : { windows: setup.seams.windows }),
    });
    const { root, node, debounce, seams } = setup;
    this.#worker =
      node === undefined
        ? undefined
        : new DiagnoseWorker(
            { node, root, script: () => sdkScript(root), debounceMs: debounce, run: seams.run },
            () => this.#collect(),
            (answer, buffers) => this.#land(answer, buffers),
          );
  }

  /** Asks for a check when `file` under the root has a new version. */
  seen(file: string, version: string): void {
    if (!this.paths.ours(file) || !SCRIPT.test(file) || file.endsWith('.d.ts')) return;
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
    return Object.fromEntries(open.map(({ name, text }) => [this.paths.project(name), text]));
  }

  /**
   * Takes a check's answer; a failed check clears the results, and it or a module that failed to
   * load puts one note on each code module.
   */
  #land(given: Answer, buffers: Buffers): void {
    const answer = checked(given);
    if ('error' in answer) {
      this.#service.logger.info(`[vibranium] ${answer.error}`);
      const why = answer.error.split('\n')[0] ?? answer.error;
      this.#notice = `vc diagnostics failed: ${why} (more in the TS server log)`;
      this.#landed = EMPTY;
    } else {
      this.#notice = loadNote(answer, this.paths);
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
    this.#worker?.dispose();
  }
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

/** The project's root, its SDK and Node, or why the plugin stays off (D1869). */
function setUp(info: TS.server.PluginCreateInfo, seams: Seams): Setup | string {
  const config = (info.config ?? {}) as PluginConfig;
  if (config.enabled === false) return 'off in tsconfig';
  const root = projectRoot(info.project.getCurrentDirectory());
  if (root === undefined) return 'no vibranium.config.yaml at or above the tsconfig: off';
  try {
    sdkScript(root);
    return { root, node: chooseNode(config.node, seams.host), debounce: config.debounce, seams };
  } catch (error) {
    return `${error instanceof Error ? error.message : String(error)}: vc diagnostics are off`;
  }
}

/** The root's shared checks, made by the first project under it. */
function joined(ts: typeof TS, info: TS.server.PluginCreateInfo, setup: Setup): RootChecks {
  const service = info.project.projectService;
  const key = new Paths(setup.root, {
    ...(setup.seams.windows === undefined ? {} : { windows: setup.seams.windows }),
  }).key(setup.root);
  const checks = ROOTS.get(key) ?? new RootChecks(ts, service, setup);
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
 * The language service with vc's diagnostics added to `getSemanticDiagnostics` (D1868); the
 * service itself when the plugin stays off, with one log line saying why.
 */
export function decorate(
  ts: typeof TS,
  info: TS.server.PluginCreateInfo,
  seams: Seams = {},
): TS.LanguageService {
  const service = info.languageService;
  const setup = setUp(info, seams);
  if (typeof setup === 'string') {
    info.project.projectService.logger.info(`[vibranium] ${setup}`);
    return service;
  }
  const checks = joined(ts, info, setup);
  return {
    ...service,
    getSemanticDiagnostics(fileName) {
      const found = service.getSemanticDiagnostics(fileName);
      checks.seen(fileName, info.languageServiceHost.getScriptVersion(fileName));
      const program = service.getProgram();
      const file = program?.getSourceFile(fileName);
      return file ? [...found, ...checks.diagnosticsOf(file, program)] : found;
    },
    dispose() {
      left(checks, info.project);
      service.dispose();
    },
  };
}
