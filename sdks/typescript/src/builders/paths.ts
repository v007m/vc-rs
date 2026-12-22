import { isAbsolute, relative, resolve, sep } from 'node:path';
import { type FileKind } from './files.js';
import { type CallSite } from './site.js';

/** Where `vc build` writes TypeScript code tests as YAML, mirroring their source paths (D335). */
export const BUILD_ROOT = '.vibranium/build/ts/';

const CODE_SUFFIX = /\.[cm]?[jt]sx?$/;
/**
 * The `.vc` marker and the `.test` or `.spec` test runners name modules with, in either order,
 * which a file ID does not keep: `crud.vc.test.ts` and `crud.test.vc.ts` are both `crud`.
 */
const MARKERS = /(?:\.vc(?:\.(?:test|spec))?|\.(?:test|spec)(?:\.vc)?)$/;

/** A Windows drive or UNC path, which a POSIX host can't place in the project. */
const WINDOWS_ROOT = /^(?:[A-Za-z]:|\/\/)/;

/**
 * `path` as one POSIX path relative to `root`, backslashes read as `/` and `.` and `..` resolved
 * against the project, so every spelling of a file gives the same overlay key. An error when the
 * path lies outside the project.
 */
export function projectPath(root: string, path: string): string {
  const slashed = path.replaceAll('\\', '/');
  const foreign = sep === '/' && WINDOWS_ROOT.test(slashed);
  const rel = foreign ? '..' : relative(root, resolve(root, slashed)).split(sep).join('/');
  if (
    rel === '' ||
    rel === '..' ||
    rel.startsWith('../') ||
    isAbsolute(rel) ||
    WINDOWS_ROOT.test(rel)
  ) {
    throw new Error(
      `${path} is not inside the project at ${root}: give add() a source path under the project root`,
    );
  }
  return rel;
}

/**
 * The module a builder was called from, as an absolute path. Bundled, eval'd or REPL code has no
 * such module in its stack, so that is an error asking for the source path instead.
 */
export function siteSource(site: CallSite): string {
  if (isAbsolute(site.file)) return site.file;
  throw new Error(
    `could not tell which module built this file (the stack names ${site.file}, as in bundled, ` +
      "eval'd or REPL code): pass its path with add(file, source)",
  );
}

/**
 * The overlay path of a code module's file: the source path under `.vibranium/build/ts/`, with
 * the kind's suffix (`services/users/crud.vc.ts` is `.vibranium/build/ts/services/users/crud.test.yaml`).
 * A `.test` or `.spec` before the code suffix goes too, before or after `.vc`, so `crud.test.ts`
 * and `crud.vc.test.ts` are `crud.test.yaml` (D1049).
 */
export function overlayPath(source: string, kind: FileKind): string {
  if (!CODE_SUFFIX.test(source)) {
    throw new Error(
      `${source} is not a code module (.ts, .js, .mts, …): give add() the path of the module that builds the file`,
    );
  }
  const bare = source.replace(CODE_SUFFIX, '');
  const stem = bare.replace(MARKERS, '') || bare;
  return `${BUILD_ROOT}${stem}.${kind}.yaml`;
}

/**
 * A definition file's ID from its project path (D139): a `.vibranium/build/ts/` or `py/` prefix, the `services/` or
 * `load/` folder and the kind suffix dropped, the rest joined with dots, and an api file named
 * like its folder collapsed (`services/users/users.api.yaml` is `users`).
 */
export function fileId(path: string, kind: FileKind | 'load'): string {
  let rest = path.replace(/^\.vibranium\/build\/(?:ts|py)\//, '');
  rest = rest.replace(/^(?:services|load)\//, '');
  rest = rest.replace(new RegExp(`\\.${kind}\\.(?:yaml|json)$`), '');
  const words = rest.split('/');
  const last = words.length - 1;
  if (kind === 'api' && last > 0 && words[last] === words[last - 1]) words.pop();
  return words.join('.');
}
