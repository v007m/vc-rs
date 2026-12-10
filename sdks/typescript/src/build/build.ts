import { lstatSync, mkdirSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { type FileBuilder } from '../builders/files.js';
import { BUILD_ROOT } from '../builders/paths.js';
import { type CallSite, formatSite } from '../builders/site.js';
import { CompileError, type Diagnostic, formatDiagnostic } from '../engine/diagnostics.js';
import { type ExportResult, type Project, type RunnerOnly, project } from '../engine/project.js';
import { findModules, loadModule } from './collect.js';
import { type FrozenValue, watchFrozen } from './frozen.js';
import { lineMap } from './maps.js';

/** `vc build`'s exit codes for an SDK build (D335). */
export const BUILT = 0;
export const RUNNER_ONLY = 1;
export const FAILED = 2;

export interface BuildOptions {
  /** The project root; the current folder when left out. */
  readonly root?: string;
  /** Exit 1 when a test runs only in the test runner (D1075). */
  readonly portable?: boolean;
  /** The environment the sidecar runs in; `process.env` when left out. */
  readonly env?: NodeJS.ProcessEnv;
  /** Where the build's report goes, a line at a time; stderr when left out. */
  readonly print?: (line: string) => void;
}

export interface BuildResult {
  /** 0 built, 1 runner-only tests under `portable`, 2 the build failed. */
  readonly exit: 0 | 1 | 2;
  /** The paths written, build files and their maps, relative to the root. */
  readonly written: readonly string[];
  readonly runnerOnly: readonly RunnerOnly[];
  readonly frozen: readonly FrozenValue[];
}

interface Loaded {
  readonly builders: readonly (readonly [path: string, file: FileBuilder])[];
  readonly frozen: readonly FrozenValue[];
}

/** A frame in the project's own code, not in a dependency. */
const ownCode =
  (root: string) =>
  (site: CallSite): boolean =>
    site.file.startsWith(`${root}${sep}`) && !site.file.includes(`${sep}node_modules${sep}`);

async function loadAll(root: string, modules: readonly string[]): Promise<Loaded> {
  const { value, frozen } = await watchFrozen(ownCode(root), async () => {
    const builders: [string, FileBuilder][] = [];
    for (const path of modules) {
      for (const file of await loadModule(root, path)) builders.push([path, file]);
    }
    return builders;
  });
  return { builders: value, frozen };
}

/** The diagnostics in the code files, which are this build's to report. */
const inCode = (diagnostics: readonly Diagnostic[]): Diagnostic[] =>
  diagnostics.filter((item) => item.site !== undefined || item.at?.file.startsWith(BUILD_ROOT));

/**
 * Removes the TypeScript build folder, and nothing outside the project. Refuses when the folder
 * is a link, or it or a folder above it leads outside the project, as the build would write there.
 */
function clear(root: string): void {
  let folder = root;
  for (const part of BUILD_ROOT.split('/').filter(Boolean)) {
    folder = join(folder, part);
    if (!lstatSync(folder, { throwIfNoEntry: false })) return;
    if (!realpathSync(folder).startsWith(`${root}${sep}`)) {
      throw new Error(`${relative(root, folder)} leads outside the project; remove it by hand`);
    }
  }
  if (lstatSync(folder).isSymbolicLink()) {
    throw new Error(`${BUILD_ROOT} leads outside the project; remove it by hand`);
  }
  rmSync(folder, { recursive: true, force: true });
}

/** A path the export gave, checked to lie in the build folder. */
function buildPath(path: string): string {
  const words = path.split('/');
  if (!path.startsWith(BUILD_ROOT) || words.includes('..') || words.includes('')) {
    throw new Error(`vc exported ${path}, which is not under ${BUILD_ROOT}`);
  }
  return path;
}

function write(root: string, p: Project, files: ExportResult['files']): string[] {
  const written: string[] = [];
  for (const [path, text] of Object.entries(files).sort(([a], [b]) => a.localeCompare(b))) {
    const target = join(root, buildPath(path));
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, text);
    written.push(path);
    const added = p.added().get(path);
    if (!added) continue;
    const map = lineMap(root, text, { from: added.from, ...added.built });
    writeFileSync(`${target}.map.json`, `${JSON.stringify(map)}\n`);
    written.push(`${path}.map.json`);
  }
  return written;
}

function report(root: string, print: (line: string) => void, result: BuildResult): void {
  for (const { call, site } of result.frozen) {
    print(
      `warning: ${formatSite(site, root)} calls ${call} while the tests load, so the build ` +
        'freezes its value; use fake.* for a value per run, or ${now} for the time',
    );
  }
  for (const entry of result.runnerOnly) {
    const what = entry.test || `${entry.path} (the whole file)`;
    const where = entry.callbacks.map((cb) => formatSite(cb.site, root)).join(', ');
    print(`skipped ${what}: it runs only in the test runner (inline function at ${where})`);
  }
  const files = result.written.filter((path) => !path.endsWith('.map.json')).length;
  print(`built ${files} file${files === 1 ? '' : 's'} into ${BUILD_ROOT}`);
}

async function exportAll(root: string, options: BuildOptions, loaded: Loaded) {
  await using p = project({ root, ...(options.env ? { env: options.env } : {}) });
  for (const [path, file] of loaded.builders) p.add(file, path);
  const exported = await p.export().catch((error: unknown) => {
    if (error instanceof CompileError)
      return { diagnostics: error.diagnostics, files: {}, runnerOnly: [] };
    throw error;
  });
  const problems = inCode(exported.diagnostics);
  if (problems.some((item) => item.severity === 'error')) return { problems, written: undefined };
  return { problems, written: write(root, p, exported.files), runnerOnly: exported.runnerOnly };
}

/**
 * `vc build` for TypeScript (D335, D1079): loads every `*.vc.ts` module under the root, exports
 * the files they build through `vc sdk serve`, and writes them with their line maps to
 * `.vibranium/build/ts/`, which it clears first. Values computed while loading are frozen (D341);
 * tests with an inline function are left out and listed (D1075).
 */
export async function build(options: BuildOptions = {}): Promise<BuildResult> {
  const print = options.print ?? ((line: string) => process.stderr.write(`${line}\n`));
  const root = realpathSync(resolve(options.root ?? '.'));
  const failed = (message: string, frozen: readonly FrozenValue[] = []): BuildResult => {
    print(`error: ${message}`);
    return { exit: FAILED, written: [], runnerOnly: [], frozen };
  };
  try {
    clear(root);
  } catch (error) {
    return failed(`could not clear ${BUILD_ROOT}: ${(error as Error).message}`);
  }
  let loaded: Loaded;
  try {
    loaded = await loadAll(root, findModules(root));
  } catch (error) {
    return failed(`could not load the code tests: ${(error as Error).stack ?? String(error)}`);
  }
  if (loaded.builders.length === 0) {
    print(`no code tests: no module under ${root} matching *.vc.ts exports a file builder`);
    return { exit: BUILT, written: [], runnerOnly: [], frozen: loaded.frozen };
  }
  try {
    const { problems, written, runnerOnly } = await exportAll(root, options, loaded);
    for (const item of problems) print(formatDiagnostic(item, root));
    if (!written) return failed('the code tests do not compile', loaded.frozen);
    const exit = options.portable && runnerOnly.length > 0 ? RUNNER_ONLY : BUILT;
    const result: BuildResult = { exit, written, runnerOnly, frozen: loaded.frozen };
    report(root, print, result);
    if (exit === RUNNER_ONLY) {
      print(`error: --portable: ${runnerOnly.length} left out, as only the test runner runs them`);
    }
    return result;
  } catch (error) {
    return failed((error as Error).message, loaded.frozen);
  }
}
