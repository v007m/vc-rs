import {
  type Collected,
  type Framework,
  type RunnerOptions,
  defineSuite,
} from '@v007m/vibranium-sdk/runner';

/** The Jest globals the runtime uses; Jest injects them into each test file's context. */
interface JestGlobals {
  describe(name: string, body: () => void): void;
  test(name: string, body: () => Promise<void>, timeout: number): void;
  beforeAll(body: () => Promise<void>, timeout: number): void;
  afterAll(body: () => Promise<void>, timeout: number): void;
  expect: { getState(): { testPath?: string } };
}

/** Jest Circus keeps its state under a private symbol; the `-t` pattern is in it. */
function namePattern(): RegExp | undefined {
  const key = Object.getOwnPropertySymbols(globalThis).find(
    (symbol) => symbol.description === 'JEST_STATE_SYMBOL',
  );
  const state = key && (globalThis as Record<symbol, unknown>)[key];
  const pattern = (state as { testNamePattern?: unknown } | undefined)?.testNamePattern;
  return pattern instanceof RegExp ? pattern : undefined;
}

function jest(): Framework {
  const g = globalThis as unknown as JestGlobals;
  let block = '';
  return {
    describe: (name, body) => {
      g.describe(name, () => {
        block = name;
        body();
        block = '';
      });
    },
    // Jest cannot skip a test once it runs, so a test vc skips passes (D1101).
    test: (name, body, timeout) => g.test(name, () => body(() => undefined), timeout),
    beforeAll: (start, timeout) => {
      const prefix = block;
      g.beforeAll(() => {
        const pattern = namePattern();
        return start((name) => pattern?.test(`${prefix} ${name}`) ?? true);
      }, timeout);
    },
    afterAll: (end, timeout) => g.afterAll(end, timeout),
    currentFile: () => g.expect.getState().testPath,
  };
}

/** Defines the Jest tests of one runner test file; the transformer's stub calls it (D1101). */
export function suite(
  file: string,
  collected: Collected,
  load: (path: string) => Promise<unknown>,
  options: RunnerOptions,
): void {
  defineSuite(jest(), { file, collected, load, options });
}
