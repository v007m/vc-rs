import { realpathSync } from 'node:fs';
import { posix } from 'node:path';

/** A path with `/` separators, as tsserver names files. */
export const slashed = (path: string): string => path.replaceAll('\\', '/');

/**
 * How the files of one project root are named and compared (D1873). The editor names them under
 * the root it opened (a symlink, `c:/` in VS Code), while V8 stacks give real paths (`C:\`); a
 * key is the path with `/` separators, moved from the real root under the editor's root, and
 * folded to lower case on Windows.
 */
export class Paths {
  readonly root: string;
  readonly #windows: boolean;
  readonly #rootKey: string;
  readonly #realKey: string | undefined;

  constructor(root: string, options: { readonly windows?: boolean; readonly real?: string } = {}) {
    this.root = slashed(root);
    this.#windows = options.windows ?? process.platform === 'win32';
    this.#rootKey = this.#fold(this.root);
    let real = options.real;
    try {
      real ??= realpathSync(root);
    } catch {
      // A root that is gone has no real path; keys keep the editor's names.
    }
    const realKey = real === undefined ? undefined : this.#fold(slashed(real));
    this.#realKey = realKey === this.#rootKey ? undefined : realKey;
  }

  #fold(path: string): string {
    return this.#windows ? path.toLowerCase() : path;
  }

  /** The key two names of one file share. */
  key(path: string): string {
    const key = this.#fold(slashed(path));
    const real = this.#realKey;
    return real && key.startsWith(`${real}/`) ? `${this.#rootKey}${key.slice(real.length)}` : key;
  }

  /** Whether `path` is under the root and outside `node_modules`. */
  ours(path: string): boolean {
    const key = this.key(path);
    return key.startsWith(`${this.#rootKey}/`) && !key.includes('/node_modules/');
  }

  /** `path` as a project path, which `diagnose` resolves against the root. */
  project(path: string): string {
    return posix.relative(this.#rootKey, this.key(path));
  }
}
