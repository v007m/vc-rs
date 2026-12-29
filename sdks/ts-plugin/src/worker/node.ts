import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { delimiter, join } from 'node:path';

/** The oldest Node the SDK runs on (`engines`), for its type stripping and load hooks. */
const OLDEST = [22, 18] as const;

/** Whether `version` (`v22.18.0`) is Node 22.18 or later. */
export function recentEnough(version: string): boolean {
  const match = /^v?(\d+)\.(\d+)\./.exec(version.trim());
  if (!match) return false;
  const [major, minor] = [Number(match[1]), Number(match[2])];
  return major > OLDEST[0] || (major === OLDEST[0] && minor >= OLDEST[1]);
}

/** The version `node --version` prints, run with no shell, or `undefined`. */
export function versionOf(node: string): string | undefined {
  const child = spawnSync(node, ['--version'], {
    encoding: 'utf8',
    shell: false,
    timeout: 5_000,
    windowsHide: true,
  });
  return child.status === 0 ? child.stdout : undefined;
}

/** What `chooseNode` looks at, a seam for tests. */
export interface NodeHost {
  readonly execPath: string;
  readonly version: string;
  readonly electron: boolean;
  readonly path: string | undefined;
  readonly windows: boolean;
  readonly versionOf: (node: string) => string | undefined;
}

const HOST: NodeHost = {
  execPath: process.execPath,
  version: process.version,
  electron: process.versions.electron !== undefined,
  path: process.env['PATH'],
  windows: process.platform === 'win32',
  versionOf,
};

/**
 * The Node a check runs on (D1876): the `node` option, else this process's when it is Node 22.18
 * or later and not Electron, else `node` on `PATH`, each version-checked; `undefined` when none
 * is. `PATH` is only ever used to find `node`.
 */
export function chooseNode(option: string | undefined, host: NodeHost = HOST): string | undefined {
  const fits = (node: string) => recentEnough(host.versionOf(node) ?? '');
  if (option) return fits(option) ? option : undefined;
  if (!host.electron && recentEnough(host.version)) return host.execPath;
  const name = host.windows ? 'node.exe' : 'node';
  return (host.path ?? '')
    .split(delimiter)
    .filter(Boolean)
    .map((dir) => join(dir, name))
    .find((node) => existsSync(node) && fits(node));
}
