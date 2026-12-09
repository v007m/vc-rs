import { createHash } from 'node:crypto';
import { stripTypeScriptTypes } from 'node:module';
import { fileURLToPath } from 'node:url';
import { YAML_TEST, collectSync, suiteStub } from '@v007m/vibranium-sdk/runner';
import { type VibraniumOptions, runnerOptions } from './options.js';

/** What Jest passes a transformer, as far as this one reads it. */
interface Options {
  readonly config: { readonly rootDir: string };
  readonly transformerConfig?: VibraniumOptions;
}

const RUNTIME = fileURLToPath(new URL('./runtime.js', import.meta.url));
const MODULE = /\.vc\.m?[jt]s$/;
const TYPESCRIPT = /\.m?ts$/;
/** New per Jest process: a test file's plan depends on the whole project, so it is never reused. */
const SESSION = `${process.pid}:${Date.now()}`;

/**
 * Turns a `*.vc` module or `*.test.yaml` file into a Jest test file, its tests the instances
 * `vibranium-sdk collect` plans (D1101), and strips the types from any TypeScript file in place,
 * so lines and columns stay the source's.
 */
function transformSource(source: string, path: string, options: Options): { code: string } {
  const own = options.transformerConfig ?? {};
  const code = TYPESCRIPT.test(path) ? stripTypeScriptTypes(source, { mode: 'strip' }) : source;
  if (!MODULE.test(path) && !YAML_TEST.test(path)) return { code };
  const root = own.root ?? options.config.rootDir;
  const stub = suiteStub(RUNTIME, path, collectSync(path, { root }), runnerOptions(own));
  return { code: `${YAML_TEST.test(path) ? '' : code}${stub}` };
}

function getCacheKey(source: string, path: string, options: Options): string {
  const hash = createHash('sha256').update(source).update('\0').update(path).update('\0');
  hash.update(JSON.stringify(options.transformerConfig ?? {}));
  if (MODULE.test(path) || YAML_TEST.test(path)) hash.update(SESSION);
  return hash.digest('hex');
}

export default { process: transformSource, getCacheKey };
