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

interface Options extends Seams {
  readonly config?: Record<string, unknown>;
  readonly open?: readonly string[];
}

/**
 * A language service over in-memory files under `root`, decorated by the plugin with a fake
 * `PluginCreateInfo`: it records log lines and `refreshDiagnostics` calls.
 */
export function harness(root: string, files: Record<string, string>, options: Options = {}) {
  const texts = new Map(Object.entries(files).map(([path, text]) => [join(root, path), text]));
  const versions = new Map([...texts.keys()].map((file) => [file, 1]));
  const host: ts.LanguageServiceHost = {
    getScriptFileNames: () => [...texts.keys()],
    getScriptVersion: (file) => String(versions.get(file) ?? 0),
    getScriptSnapshot: (file) => {
      const text = texts.get(file) ?? ts.sys.readFile(file);
      return text === undefined ? undefined : ts.ScriptSnapshot.fromString(text);
    },
    getCurrentDirectory: () => root,
    getCompilationSettings: () => ({ strict: true, noEmit: true, allowJs: true }),
    getDefaultLibFileName: (settings) => ts.getDefaultLibFilePath(settings),
    fileExists: (file) => texts.has(file) || ts.sys.fileExists(file),
    readFile: (file) => texts.get(file) ?? ts.sys.readFile(file),
  };
  const logs: string[] = [];
  let refreshes = 0;
  const open = new Set((options.open ?? Object.keys(files)).map((path) => join(root, path)));
  const languageService = ts.createLanguageService(host);
  const info = {
    languageService,
    languageServiceHost: host,
    config: options.config ?? { debounce: 1 },
    project: {
      getCurrentDirectory: () => root,
      projectService: { logger: { info: (line: string) => logs.push(line) } },
      refreshDiagnostics: () => (refreshes += 1),
      getScriptInfo: (file: string) => ({ isScriptOpen: () => open.has(file) }),
    },
  } as unknown as ts.server.PluginCreateInfo;
  const service = decorate(ts, info, options);
  return {
    service,
    languageService,
    logs,
    refreshes: () => refreshes,
    /** The plugin's diagnostics of `path`. */
    vc: (path: string) =>
      service.getSemanticDiagnostics(join(root, path)).filter((item) => item.source === 'vc'),
    edit(path: string, text: string) {
      texts.set(join(root, path), text);
      versions.set(join(root, path), (versions.get(join(root, path)) ?? 0) + 1);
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
