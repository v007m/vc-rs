import { posix } from 'node:path';
import type TS from 'typescript';
import {
  type Answer,
  type Buffers,
  CODE_TEST,
  BASE_CODE,
  DiagnoseWorker,
  type Landed,
  type NodeHost,
  type RunChild,
  type Shown,
  chooseNode,
  projectRoot,
  rebased,
  sdkScript,
  shownByFile,
  slashed,
} from './worker/index.js';

/** The plugin's entry in tsconfig's `compilerOptions.plugins` (D1872, D1876, D1877). */
export interface PluginConfig {
  readonly enabled?: boolean;
  readonly node?: string;
  readonly debounce?: number;
}

/** What tests swap: the child run and what the Node choice sees. */
export interface Seams {
  readonly run?: RunChild;
  readonly host?: NodeHost;
}

const NO_NODE =
  'vc diagnostics need Node 22.18 or later: set the plugin\'s "node" option to one, or put one on PATH';

/** The vc diagnostics of one tsserver project: what landed, and when to check again. */
class VcDiagnostics {
  readonly #ts: typeof TS;
  readonly #info: TS.server.PluginCreateInfo;
  readonly #root: string;
  readonly #versions = new Map<string, string>();
  #landed: Landed = { shown: new Map(), texts: new Map() };
  readonly worker: DiagnoseWorker | undefined;

  constructor(ts: typeof TS, info: TS.server.PluginCreateInfo, setup: Setup) {
    this.#ts = ts;
    this.#info = info;
    this.#root = slashed(setup.root);
    this.worker =
      setup.node === undefined
        ? undefined
        : new DiagnoseWorker(
            { ...setup, node: setup.node, debounceMs: setup.debounce, run: setup.run },
            () => this.#collect(),
            (answer, buffers) => this.#land(answer, buffers),
          );
  }

  #ours(file: string): boolean {
    return file.startsWith(`${this.#root}/`) && !file.includes('/node_modules/');
  }

  /** Asks for a check when `file` under the root has changed since it was last seen. */
  seen(file: string): void {
    if (!this.#ours(file) || file.endsWith('.d.ts')) return;
    const version = this.#info.languageServiceHost.getScriptVersion(file);
    if (this.#versions.get(file) === version) return;
    this.#versions.set(file, version);
    this.worker?.request();
  }

  /** Every open file under the root, by project path; none when a code module will not strip. */
  #collect(): Buffers | undefined {
    const service = this.#info.languageService;
    const open = (service.getProgram()?.getSourceFiles() ?? []).filter(
      (file) =>
        !file.isDeclarationFile &&
        this.#ours(file.fileName) &&
        this.#info.project.getScriptInfo(file.fileName)?.isScriptOpen() === true,
    );
    const broken = open.some(
      (file) =>
        CODE_TEST.test(file.fileName) && service.getSyntacticDiagnostics(file.fileName).length > 0,
    );
    if (broken) return undefined;
    return Object.fromEntries(
      open.map((file) => [posix.relative(this.#root, file.fileName), file.text]),
    );
  }

  #land(answer: Answer, buffers: Buffers): void {
    if ('error' in answer) {
      this.#info.project.projectService.logger.info(`[vibranium] ${answer.error}`);
      return;
    }
    this.#landed = shownByFile(this.#ts, answer.diagnostics, { root: this.#root, buffers });
    this.#info.project.refreshDiagnostics();
  }

  /** The vc diagnostics of `file`, as tsserver shows them. */
  diagnosticsOf(file: TS.SourceFile, program: TS.Program | undefined): TS.Diagnostic[] {
    const ts = this.#ts;
    if (!this.worker) {
      if (!CODE_TEST.test(file.fileName) || !this.#ours(file.fileName)) return [];
      const category = ts.DiagnosticCategory.Message;
      return [
        {
          file,
          start: 0,
          length: 0,
          messageText: NO_NODE,
          category,
          code: BASE_CODE,
          source: 'vc',
        },
      ];
    }
    const landed = this.#landed;
    return (landed.shown.get(file.fileName) ?? []).map((shown) =>
      diagnosticOf(ts, { file, program, texts: landed.texts }, shown),
    );
  }
}

const CATEGORY = { error: 'Error', warning: 'Warning', info: 'Message' } as const;

/** Where a shown diagnostic goes: its file, the program, and the texts its check read. */
interface Target {
  readonly file: TS.SourceFile;
  readonly program: TS.Program | undefined;
  readonly texts: ReadonlyMap<string, string>;
}

/** A shown diagnostic as tsserver's, moved into each file's current text. */
function diagnosticOf(ts: typeof TS, target: Target, shown: Shown): TS.Diagnostic {
  const { file, program, texts } = target;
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
    ...rebased(shown, texts.get(file.fileName), file.text),
    messageText: [shown.message, ...elsewhere].join('\n'),
    category: ts.DiagnosticCategory[CATEGORY[shown.severity]],
    code: shown.code,
    source: 'vc',
    ...(related.length > 0 ? { relatedInformation: related } : {}),
  };
}

/** Where the plugin runs checks from, once it has found them. */
interface Setup {
  readonly root: string;
  readonly script: string;
  readonly node: string | undefined;
  readonly debounce: number | undefined;
  readonly run: RunChild | undefined;
}

/** The project's root, SDK and Node, or why the plugin stays off (D1869). */
function setUp(info: TS.server.PluginCreateInfo, seams: Seams): Setup | string {
  const config = (info.config ?? {}) as PluginConfig;
  if (config.enabled === false) return 'off in tsconfig';
  const root = projectRoot(info.project.getCurrentDirectory());
  if (root === undefined) return 'no vibranium.config.yaml at or above the tsconfig: off';
  try {
    const script = sdkScript(root);
    const node = chooseNode(config.node, seams.host);
    return { root, script, node, debounce: config.debounce, run: seams.run };
  } catch (error) {
    return `${error instanceof Error ? error.message : String(error)}: vc diagnostics are off`;
  }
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
  const vc = new VcDiagnostics(ts, info, setup);
  return {
    ...service,
    getSemanticDiagnostics(fileName) {
      const found = service.getSemanticDiagnostics(fileName);
      vc.seen(fileName);
      const program = service.getProgram();
      const file = program?.getSourceFile(fileName);
      return file ? [...found, ...vc.diagnosticsOf(file, program)] : found;
    },
    dispose() {
      vc.worker?.dispose();
      service.dispose();
    },
  };
}
