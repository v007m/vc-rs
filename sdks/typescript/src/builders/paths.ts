import { isAbsolute, relative, sep } from 'node:path';
import { type FileKind } from './files.js';

/** Where `vc build` writes TypeScript code tests as YAML, mirroring their source paths (D335). */
export const BUILD_ROOT = '.vibranium/build/ts/';

const CODE_SUFFIX = /(?:\.vc)?\.[cm]?[jt]sx?$/;

/** `path` relative to `root`, with `/` separators; an error when it lies outside the project. */
export function projectPath(root: string, path: string): string {
  const rel = isAbsolute(path) ? relative(root, path) : path;
  const posix = rel.split(sep).join('/');
  if (posix === '' || posix.startsWith('../') || posix === '..' || isAbsolute(posix)) {
    throw new Error(`${path} is not inside the project at ${root}`);
  }
  return posix;
}

/**
 * The overlay path of a code module's file: the source path under `.vibranium/build/ts/`, with
 * the kind's suffix (`services/users/crud.vc.ts` is `.vibranium/build/ts/services/users/crud.test.yaml`).
 */
export function overlayPath(source: string, kind: FileKind): string {
  const stem = source.replace(CODE_SUFFIX, '');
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
