import { FAILED, type BuildOptions, build } from './build.js';

const USAGE = 'usage: vibranium-sdk build [--portable]';

/** The `vibranium-sdk` bin that `vc build` runs (D1079): `build [--portable]`, in the project root. */
export async function main(
  args: readonly string[],
  options: Omit<BuildOptions, 'portable'> = {},
): Promise<number> {
  const [command, ...flags] = args;
  if (command === '--help' || command === '-h') {
    (options.print ?? ((line: string) => process.stdout.write(`${line}\n`)))(USAGE);
    return 0;
  }
  const unknown = flags.filter((flag) => flag !== '--portable');
  if (command !== 'build' || unknown.length > 0) {
    const print = options.print ?? ((line: string) => process.stderr.write(`${line}\n`));
    print(`error: ${command === 'build' ? `unknown flag ${unknown[0]}` : 'no build command'}`);
    print(USAGE);
    return FAILED;
  }
  return (await build({ ...options, portable: flags.includes('--portable') })).exit;
}
