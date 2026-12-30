import { realpathSync } from 'node:fs';
import { posix } from 'node:path';

/** A path with `/` separators, as tsserver names files. */
export const slashed = (path: string): string => path.replaceAll('\\', '/');

const WINDOWS = process.platform === 'win32';

/** A path as compared: `/` separators, and lower case on Windows, where case does not count. */
const folded = (path: string, windows: boolean): string =>
  windows ? slashed(path).toLowerCase() : slashed(path);

/** Whether `path` is `dir` or under it, compared as the platform compares paths. */
export function inside(path: string, dir: string, windows: boolean = WINDOWS): boolean {
  const [file, folder] = [folded(path, windows), folded(dir, windows).replace(/\/$/, '')];
  return file === folder || file.startsWith(`${folder}/`);
}

/**
 * How the files of one project root are named and compared (D1873). The editor names them under
 * the root it opened (a symlink, `c:/` in VS Code), while V8 stacks give real paths (`C:\`); a
 * path under the real root is moved under the editor's root, keeping its own case, and a key
 * (for comparing only) is that path folded to lower case on Windows.
 */
export class Paths {
  readonly root: string;
  readonly #windows: boolean;
  readonly #real: string | undefined;

  constructor(root: string, options: { readonly windows?: boolean; readonly real?: string } = {}) {
    this.root = slashed(root).replace(/\/$/, '');
    this.#windows = options.windows ?? WINDOWS;
    let real = options.real;
    try {
      real ??= realpathSync(root);
    } catch {
      // A root that is gone has no real path; paths keep the editor's names.
    }
    const realRoot = real === undefined ? undefined : slashed(real).replace(/\/$/, '');
    this.#real = realRoot !== undefined && !this.#same(realRoot, this.root) ? realRoot : undefined;
  }

  #same(one: string, other: string): boolean {
    return folded(one, this.#windows) === folded(other, this.#windows);
  }

  /** `path` with `/` separators, moved from the real root under the editor's root. */
  #moved(path: string): string {
    const file = slashed(path);
    const real = this.#real;
    if (real === undefined || !inside(file, real, this.#windows)) return file;
    return `${this.root}${file.slice(real.length)}`;
  }

  /** The key two names of one file share. */
  key(path: string): string {
    return folded(this.#moved(path), this.#windows);
  }

  /** Whether `path` is under the root and outside its `node_modules` (the root may be in one). */
  ours(path: string): boolean {
    const file = this.#moved(path);
    return (
      inside(file, this.root, this.#windows) &&
      !this.#same(file, this.root) &&
      !folded(file.slice(this.root.length), this.#windows).includes('/node_modules/')
    );
  }

  /** `path` as a project path in its own case, which `diagnose` resolves against the root. */
  project(path: string): string {
    const file = this.#moved(path);
    return inside(file, this.root, this.#windows)
      ? file.slice(this.root.length + 1)
      : posix.relative(this.root, file);
  }

  /** A project path as a path under the root. */
  under(project: string): string {
    return `${this.root}/${project}`;
  }
}
