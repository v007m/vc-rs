import { resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  CODE_TEST,
  YAML_TEST,
  type RunnerOptions,
  build,
  collectSync,
  suiteStub,
} from '@v007m/vibranium-sdk/runner';
import { type Plugin, configDefaults } from 'vitest/config';

/** The plugin's options; `profile`, `sets` and `timeout` apply to every vc run it starts. */
export interface VibraniumOptions extends RunnerOptions {
  /** The vc project root; the Vitest root when not given. */
  readonly root?: string;
  /** The YAML test files to run, as globs; `['**\/*.test.yaml']` when not given. */
  readonly include?: readonly string[];
  /** Runs `vibranium-sdk build` at start and after each code module changes in watch mode. */
  readonly build?: boolean;
}

/** The code test modules that are Vitest test files: the ESM ones (D1095). */
const MODULES = ['**/*.vc.{ts,mts,js,mjs}'];
const MODULE = /\.vc\.m?[jt]s$/;
const RUNTIME = fileURLToPath(
  new URL(import.meta.url.endsWith('.ts') ? './runtime.ts' : './runtime.js', import.meta.url),
);

const fileOf = (id: string): string => id.replace(/[?#].*$/, '');

/** A test file of the project's own: under the root, not in node_modules or `.vibranium`. */
const owned = (root: string, file: string): boolean =>
  file.startsWith(`${root}${sep}`) &&
  !file.includes(`${sep}node_modules${sep}`) &&
  !file.includes(`${sep}.vibranium${sep}`);

/**
 * Runs Vibranium tests as Vitest tests (D338): each `*.vc.ts` module and `*.test.yaml` file is a
 * test file, each test instance a test, so filters, shards, watch mode and editors work as usual.
 */
export function vibranium(options: VibraniumOptions = {}): Plugin {
  let root = resolve(options.root ?? process.cwd());
  const runner: RunnerOptions = {
    ...(options.profile === undefined ? {} : { profile: options.profile }),
    ...(options.sets === undefined ? {} : { sets: options.sets }),
    ...(options.timeout === undefined ? {} : { timeout: options.timeout }),
  };
  const stub = (file: string) => suiteStub(RUNTIME, file, collectSync(file, { root }), runner);
  return {
    name: 'vibranium',
    enforce: 'post',
    config(config) {
      const test = config.test ?? {};
      return {
        test: {
          include: [
            ...(test.include ? [] : configDefaults.include),
            ...MODULES,
            ...(options.include ?? ['**/*.test.yaml']),
          ],
          exclude: [...(test.exclude ? [] : configDefaults.exclude), '**/.vibranium/**'],
          forceRerunTriggers: [
            ...(test.forceRerunTriggers ? [] : configDefaults.forceRerunTriggers),
            '**/*.api.yaml',
            '**/vibranium.config.yaml',
          ],
        },
      };
    },
    configResolved(config) {
      root = resolve(options.root ?? config.root);
    },
    load(id) {
      const file = fileOf(id);
      return YAML_TEST.test(file) && owned(root, file) ? stub(file) : undefined;
    },
    transform(code, id) {
      const file = fileOf(id);
      if (!MODULE.test(file) || !owned(root, file)) return undefined;
      return { code: code + stub(file), map: null };
    },
    async configureServer(server) {
      if (!options.build) return;
      const print = (line: string) => server.config.logger.info(line);
      const rebuild = () => build({ root, print }).catch((error: unknown) => print(String(error)));
      await rebuild();
      let timer: NodeJS.Timeout | undefined;
      server.watcher.on('all', (_, path) => {
        if (!CODE_TEST.test(path) || !owned(root, resolve(path))) return;
        clearTimeout(timer);
        timer = setTimeout(() => void rebuild(), 100);
      });
    },
  };
}
