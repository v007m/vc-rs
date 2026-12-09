import { collectCommand } from '../runner/collect.js';
import { FAILED, type BuildOptions, build } from './build.js';

const USAGE = 'usage: vibranium-sdk build [--portable] | collect <file>';

/**
 * The `vibranium-sdk` bin, run in the project root: `build [--portable]` is what `vc build` runs
 * (D1079); `collect <file>` plans a test runner's file for the plugins (D1094).
 */
export async function main(
  args: readonly string[],
  options: Omit<BuildOptions, 'portable'> = {},
): Promise<number> {
  const [command, ...flags] = args;
  if (command === '--help' || command === '-h') {
    (options.print ?? ((line: string) => process.stdout.write(`${line}\n`)))(USAGE);
    return 0;
  }
  if (command === 'collect' && flags.length === 1) {
    const print = options.print ?? ((line: string) => process.stdout.write(`${line}\n`));
    print(
      await collectCommand(flags[0] as string, {
        root: options.root ?? process.cwd(),
        ...(options.env ? { env: options.env } : {}),
      }),
    );
    return 0;
  }
  const unknown = flags.filter((flag) => flag !== '--portable');
  if (command !== 'build' || unknown.length > 0) {
    const print = options.print ?? ((line: string) => process.stderr.write(`${line}\n`));
    print(`error: ${command === 'build' ? `unknown flag ${unknown[0]}` : 'no command'}`);
    print(USAGE);
    return FAILED;
  }
  return (await build({ ...options, portable: flags.includes('--portable') })).exit;
}
