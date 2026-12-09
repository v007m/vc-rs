import { type Collected } from './collect.js';
import { type RunnerOptions } from './suite.js';

/**
 * The code a plugin appends to a runner test file (a code module after its own code, or all of a
 * YAML test file): it defines the file's tests through `runtime`'s `suite(file, collected, load,
 * options)`, and imports modules through the framework.
 */
export function suiteStub(
  runtime: string,
  file: string,
  collected: Collected,
  options: RunnerOptions = {},
): string {
  const [path, plan, rest] = [file, collected, options].map((value) => JSON.stringify(value));
  return (
    `\nimport { suite as __vcSuite } from ${JSON.stringify(runtime)};\n` +
    `__vcSuite(${path}, ${plan}, (path) => import(path), ${rest});\n`
  );
}
