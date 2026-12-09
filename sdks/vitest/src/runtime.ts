import {
  type Collected,
  type Framework,
  type RunnerOptions,
  defineSuite,
} from '@v007m/vibranium-sdk/runner';
import { afterAll, beforeAll, describe, expect, test } from 'vitest';

/** Whether the test `name` of a describe block runs, once `-t`, `.only` and `.skip` apply. */
const runs = (suite: { readonly tasks: readonly { name: string; mode: string }[] }, name: string) =>
  suite.tasks.some((task) => task.name === name && task.mode === 'run');

const vitest: Framework = {
  describe: (name, body) => {
    describe(name, body);
  },
  test: (name, body, timeout) => {
    test(name, ({ skip }) => body((reason) => skip(reason)), timeout);
  },
  beforeAll: (start, timeout) => {
    // Vitest reads a hook's first parameter as fixtures; the suite is the second.
    // eslint-disable-next-line no-empty-pattern
    beforeAll(({}, suite) => start((name) => runs(suite, name)), timeout);
  },
  afterAll: (end, timeout) => {
    afterAll(end, timeout);
  },
  currentFile: () => expect.getState().testPath,
};

/** Defines the Vitest tests of one runner test file; the plugin's stub calls it (D1095). */
export function suite(
  file: string,
  collected: Collected,
  load: (path: string) => Promise<unknown>,
  options: RunnerOptions,
): void {
  defineSuite(vitest, { file, collected, load, options });
}
