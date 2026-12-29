import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { dirname, join, sep } from 'node:path';

const CONFIG = 'vibranium.config.yaml';
const SDK = '@v007m/vibranium-sdk';
const BIN = 'vibranium-sdk';

/** The nearest folder at or above `from` that holds `vibranium.config.yaml` (D1869). */
export function projectRoot(from: string): string | undefined {
  for (let dir = from; ; dir = dirname(dir)) {
    if (existsSync(join(dir, CONFIG))) return dir;
    if (dirname(dir) === dir) return undefined;
  }
}

const within = (path: string, dir: string): boolean =>
  path === dir || path.startsWith(dir.endsWith(sep) ? dir : `${dir}${sep}`);

const real = (path: string, missing: string): string => {
  try {
    return realpathSync(path);
  } catch {
    throw new Error(missing);
  }
};

/**
 * The script of the root's own SDK: `bin["vibranium-sdk"]` of
 * `node_modules/@v007m/vibranium-sdk/package.json`, refused when the package resolves outside the
 * root or the bin outside the package, as `vc build` finds it (D335). Throws why there is none.
 */
export function sdkScript(root: string): string {
  const realRoot = real(root, `the project root ${root} is gone`);
  const pkg = real(join(root, 'node_modules', SDK), `${SDK} is not installed`);
  if (!within(pkg, realRoot)) throw new Error(`${SDK} resolves to a folder outside the project`);
  let bin: unknown;
  try {
    const manifest = JSON.parse(readFileSync(join(pkg, 'package.json'), 'utf8')) as {
      bin?: Record<string, unknown>;
    };
    bin = manifest.bin?.[BIN];
  } catch {
    throw new Error(`${SDK} has no readable package.json`);
  }
  if (typeof bin !== 'string') throw new Error(`${SDK} has no \`${BIN}\` bin`);
  const script = real(join(pkg, bin), `the \`${BIN}\` bin is missing`);
  if (!within(script, pkg)) throw new Error(`the \`${BIN}\` bin leads outside ${SDK}`);
  return script;
}
