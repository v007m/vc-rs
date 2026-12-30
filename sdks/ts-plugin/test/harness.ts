import { mkdirSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import ts from 'typescript';
import { type Seams, decorate } from '../src/plugin.js';
import { type AnswerDiagnostic, type ChildRequest } from '../src/worker/index.js';

/** A scratch project with a config and an installed SDK whose bin is `cli.js`. */
export function scratchRoot(files: Readonly<Record<string, string>> = {}): string {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'vc-ts-plugin-')));
  const all: Record<string, string> = {
    'vibranium.config.yaml': 'name: scratch\n',
    'node_modules/@v007m/vibranium-sdk/package.json': '{"bin":{"vibranium-sdk":"./cli.js"}}\n',
    'node_modules/@v007m/vibranium-sdk/cli.js': '',
    ...files,
  };
  for (const [path, text] of Object.entries(all)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  return root;
}

/** A diagnostic as `diagnose` answers it, at `site`. */
export const answered = (
  site: AnswerDiagnostic['site'],
  extra: Partial<AnswerDiagnostic> = {},
): AnswerDiagnostic => ({
  code: 'V2001',
  severity: 'error',
  message: 'unknown api BROKEN',
  text: 'no api has this ID',
  site,
  secondary: [],
  notes: [],
  help: [],
  fixes: [],
  ...extra,
});

/** The 1-based line and column of the first `marker` in `text`, plus `skip` characters. */
export function siteOf(file: string, text: string, marker: string, skip = 0) {
  const offset = text.indexOf(marker) + skip;
  const before = text.slice(0, offset).split('\n');
  return { file, line: before.length, column: (before.at(-1)?.length ?? 0) + 1 };
}

/** The editor's side every project shares: the texts, which are open, and tsserver's log. */
export interface World {
  readonly texts: Map<string, string>;
  readonly versions: Map<string, number>;
  readonly open: Set<string>;
  readonly logs: string[];
  /** The directory watches the plugin asked tsserver's host for. */
  readonly watches: Watch[];
  readonly projectService: unknown;
}

/** A directory watch: tests call `changed` as the host would. */
export interface Watch {
  readonly path: string;
  readonly recursive: boolean | undefined;
  readonly changed: (file: string) => void;
  closed: boolean;
}

export function world(): World {
  const texts = new Map<string, string>();
  const versions = new Map<string, number>();
  const open = new Set<string>();
  const logs: string[] = [];
  const watches: Watch[] = [];
  const projectService = {
    logger: { info: (line: string) => logs.push(line) },
    host: {
      watchDirectory(path: string, changed: (file: string) => void, recursive?: boolean) {
        const watch: Watch = { path, recursive, changed, closed: false };
        watches.push(watch);
        return { close: () => (watch.closed = true) };
      },
    },
    get openFiles() {
      return new Map([...open].map((file) => [file, undefined]));
    },
    getScriptInfo: (file: string) => {
      const text = texts.get(file);
      if (text === undefined) return undefined;
      return {
        fileName: file,
        getSnapshot: () => ts.ScriptSnapshot.fromString(text),
        isScriptOpen: () => open.has(file),
      };
    },
  };
  return { texts, versions, open, logs, watches, projectService };
}

interface Options extends Seams {
  readonly config?: Record<string, unknown>;
  readonly open?: readonly string[];
  readonly world?: World;
  /** The folder the tsconfig is in; the root when left out. */
  readonly folder?: string;
}

/**
 * A language service over in-memory files under `root`, decorated by the plugin with a fake
 * `PluginCreateInfo`: it records log lines and `refreshDiagnostics` calls.
 */
export function harness(root: string, files: Record<string, string>, options: Options = {}) {
  const shared = options.world ?? world();
  const own = Object.keys(files).map((path) => join(root, path));
  for (const [path, text] of Object.entries(files)) {
    shared.texts.set(join(root, path), text);
    shared.versions.set(join(root, path), 1);
  }
  for (const path of options.open ?? Object.keys(files)) shared.open.add(join(root, path));
  const host: ts.LanguageServiceHost = {
    getScriptFileNames: () => own,
    getScriptVersion: (file) => String(shared.versions.get(file) ?? 0),
    getScriptSnapshot: (file) => {
      const text = shared.texts.get(file) ?? ts.sys.readFile(file);
      return text === undefined ? undefined : ts.ScriptSnapshot.fromString(text);
    },
    getCurrentDirectory: () => options.folder ?? root,
    getCompilationSettings: () => ({ strict: true, noEmit: true, allowJs: true }),
    getDefaultLibFileName: (settings) => ts.getDefaultLibFilePath(settings),
    fileExists: (file) => shared.texts.has(file) || ts.sys.fileExists(file),
    readFile: (file) => shared.texts.get(file) ?? ts.sys.readFile(file),
  };
  let refreshes = 0;
  const languageService = ts.createLanguageService(host);
  const info = {
    languageService,
    languageServiceHost: host,
    config: options.config ?? { debounce: 1 },
    project: {
      getCurrentDirectory: () => options.folder ?? root,
      projectService: shared.projectService,
      refreshDiagnostics: () => (refreshes += 1),
    },
  } as unknown as ts.server.PluginCreateInfo;
  // Tests fire file changes right after a check; the quiet window after one is its own test.
  const service = decorate(ts, info, { quietMs: 0, ...options });
  return {
    service,
    languageService,
    info,
    logs: shared.logs,
    world: shared,
    refreshes: () => refreshes,
    /** The plugin's diagnostics of `path`. */
    vc: (path: string) =>
      service.getSemanticDiagnostics(join(root, path)).filter((item) => item.source === 'vc'),
    edit(path: string, text: string) {
      shared.texts.set(join(root, path), text);
      shared.versions.set(join(root, path), (shared.versions.get(join(root, path)) ?? 0) + 1);
    },
  };
}

/** A fake child: each run is recorded and waits until the test answers it. */
export function fakeChild() {
  const runs: { request: ChildRequest; answer: (diagnostics: AnswerDiagnostic[]) => void }[] = [];
  const run = (request: ChildRequest) =>
    new Promise<{ root: string; diagnostics: AnswerDiagnostic[] }>((resolve) => {
      runs.push({ request, answer: (diagnostics) => resolve({ root: request.root, diagnostics }) });
    });
  return { runs, run };
}
