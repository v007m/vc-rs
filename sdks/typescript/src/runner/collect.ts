import { spawnSync } from 'node:child_process';
import { relative, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { fileId } from '../builders/paths.js';
import { CODE_TEST, buildersOf, findModules } from '../build/collect.js';
import { CompileError, formatDiagnostic } from '../engine/diagnostics.js';
import { type PlannedInstance } from '../engine/plan.js';
import { Project, type ProjectOptions } from '../engine/project.js';

/** A YAML test file a test runner runs as one of its own test files (D1095). */
export const YAML_TEST = /\.test\.yaml$/;

/** One test instance as the test runner names it. */
export interface CollectedInstance {
  /** The instance's label less its `fileId#`: `rejectsBadEmail › missing @ [repeat 2]`. */
  readonly name: string;
  /** The test's full ID. */
  readonly test: string;
  /** Which instance of its test this is, from 1, as `test:n` selects it (D140). */
  readonly ordinal: number;
  /** The example row, from 0, when the test has examples. */
  readonly exampleRow?: number;
  /** The repeat, from 0. */
  readonly repeatIndex: number;
}

/** The instances of one test file, in run order. */
export interface CollectedFile {
  readonly id: string;
  readonly instances: readonly CollectedInstance[];
}

/** What one runner test file holds: its vc test files, or why they could not be planned. */
export type Collected =
  | { readonly root: string; readonly files: readonly CollectedFile[] }
  | { readonly root: string; readonly error: string };

/** A project path (`/`-separated, relative to `root`) for `file`. */
export const projectPathOf = (root: string, file: string): string =>
  relative(root, resolve(root, file)).split(sep).join('/');

/**
 * Loads every code test module under `root` with `load`, so a module's inline functions are
 * those of the process that runs them, and adds the files they build to `p`.
 */
export async function addModules(
  p: Project,
  load: (path: string) => Promise<unknown>,
  extra?: string,
): Promise<void> {
  const modules = findModules(p.root);
  if (extra !== undefined && CODE_TEST.test(extra) && !modules.includes(extra)) modules.push(extra);
  for (const path of modules) {
    for (const file of buildersOf(await load(resolve(p.root, path)))) p.add(file, path);
  }
}

/** The vc test file IDs `path` holds: the test files a module builds, or a YAML test file's. */
function idsOf(p: Project, path: string): string[] {
  if (YAML_TEST.test(path)) return [fileId(path, 'test')];
  return [...p.added().values()]
    .filter((file) => file.from === path && file.built.kind === 'test')
    .map((file) => file.id);
}

function grouped(ids: readonly string[], planned: readonly PlannedInstance[]): CollectedFile[] {
  const seen = new Map<string, number>();
  return ids.map((id) => ({
    id,
    instances: planned
      .filter((item) => item.test.startsWith(`${id}#`))
      .map((item) => {
        const ordinal = (seen.get(item.test) ?? 0) + 1;
        seen.set(item.test, ordinal);
        return {
          name: item.label.slice(id.length + 1),
          test: item.test,
          ordinal,
          ...(item.exampleRow === undefined ? {} : { exampleRow: item.exampleRow }),
          repeatIndex: item.repeatIndex,
        };
      }),
  }));
}

const failure = (root: string, error: unknown): string =>
  error instanceof CompileError
    ? [
        ...error.diagnostics
          .filter((item) => item.severity === 'error')
          .map((item) => formatDiagnostic(item, root)),
        'error: the tests do not compile',
      ].join('\n')
    : String(error instanceof Error ? (error.stack ?? error) : error);

/**
 * Plans the vc tests that `file` (a `*.vc.ts` module or a `*.test.yaml` file) holds, each
 * instance as one runner test (D1094). Every code module loads natively, with its builders, so
 * an api file built in code is there for a YAML test.
 */
export async function collect(
  file: string,
  options: Omit<ProjectOptions, 'onCallbackError'>,
): Promise<Collected> {
  const root = resolve(options.root);
  const path = projectPathOf(root, file);
  try {
    await using p = new Project({ ...options, root });
    await addModules(p, (module) => import(pathToFileURL(module).href), path);
    const ids = idsOf(p, path);
    if (ids.length === 0) return { root, files: [] };
    const plan = await p.plan({ select: ids });
    return { root, files: grouped(ids, plan.instances) };
  } catch (error) {
    return { root, error: failure(root, error) };
  }
}

/** The line `vibranium-sdk collect` prints its answer on. */
export const COLLECTED = 'vibranium-collected ';

/** What `collect` prints for `file`. */
export async function collectCommand(
  file: string,
  options: Omit<ProjectOptions, 'onCallbackError'>,
): Promise<string> {
  return `${COLLECTED}${JSON.stringify(await collect(file, options))}`;
}

/**
 * `collect()` in a child process (`vibranium-sdk collect <file>`), for a test runner that
 * transforms files synchronously; a child loads each module afresh, so a watch rerun sees edits,
 * and a module's own import cycle cannot hang the transform.
 */
export function collectSync(
  file: string,
  options: { readonly root: string; readonly env?: NodeJS.ProcessEnv },
): Collected {
  const root = resolve(options.root);
  const cli = fileURLToPath(new URL('./cli.js', import.meta.url));
  const child = spawnSync(process.execPath, [cli, 'collect', file], {
    cwd: root,
    env: options.env ?? process.env,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  const line = child.stdout?.split('\n').find((text) => text.startsWith(COLLECTED));
  if (line) return JSON.parse(line.slice(COLLECTED.length)) as Collected;
  const why = child.error ? String(child.error) : (child.stderr ?? '').trim();
  return { root, error: `vibranium-sdk collect ${file} failed: ${why || `exit ${child.status}`}` };
}
