import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

/** The platforms a `@v007m/vibranium-<platform>-<arch>` package ships `vc` for (D1082). */
export const PLATFORMS = [
  'darwin-arm64',
  'darwin-x64',
  'linux-x64',
  'linux-arm64',
  'win32-x64',
] as const;

/** Where the SDK looks for `vc` besides `VIBRANIUM_BIN`: the host and its installed packages. */
export interface Host {
  readonly platform: string;
  readonly arch: string;
  /** The path of an installed package's `package.json`, or `undefined` when it is not installed. */
  packageJson(name: string): string | undefined;
}

const require = createRequire(import.meta.url);

/** This process's host, resolving packages from the SDK's own folder as Node would. */
export const currentHost: Host = {
  platform: process.platform,
  arch: process.arch,
  packageJson(name) {
    try {
      return require.resolve(`${name}/package.json`);
    } catch {
      return undefined;
    }
  },
};

/** The platform package for a host, or `undefined` when no `vc` is built for it. */
export function platformPackage(host: Pick<Host, 'platform' | 'arch'>): string | undefined {
  const key = `${host.platform}-${host.arch}`;
  return (PLATFORMS as readonly string[]).includes(key) ? `@v007m/vibranium-${key}` : undefined;
}

/** `vc` inside an installed platform package, or `undefined`. */
function bundled(host: Host): string | undefined {
  const name = platformPackage(host);
  const manifest = name === undefined ? undefined : host.packageJson(name);
  if (manifest === undefined) return undefined;
  const bin = join(dirname(manifest), 'bin', host.platform === 'win32' ? 'vc.exe' : 'vc');
  if (!existsSync(bin)) throw new SidecarError(`${name} is installed but has no ${bin}`);
  return bin;
}

/** No `vc` binary was found, or the sidecar could not start. */
export class SidecarError extends Error {
  override readonly name: string = 'SidecarError';
}

/**
 * The `vc` binary: `VIBRANIUM_BIN`, else the one in the `@v007m/vibranium-<platform>-<arch>`
 * optional dependency; never a `PATH` lookup (D1082).
 */
export function vcBinary(env: NodeJS.ProcessEnv, host: Host = currentHost): string {
  const set = env['VIBRANIUM_BIN'];
  if (set) return set;
  const found = bundled(host);
  if (found !== undefined) return found;
  const pkg = platformPackage(host);
  const install =
    pkg === undefined
      ? `no vc is published for ${host.platform}-${host.arch}`
      : `${pkg} is not installed`;
  throw new SidecarError(
    `VIBRANIUM_BIN is not set and ${install}: set VIBRANIUM_BIN to the path of the vc binary, or install the SDK with its optional dependencies (the SDK never looks on PATH)`,
  );
}
