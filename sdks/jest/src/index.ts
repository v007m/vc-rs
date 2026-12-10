import { fileURLToPath } from 'node:url';
import { type VibraniumOptions } from './options.js';

export type { VibraniumOptions } from './options.js';

const TRANSFORM = fileURLToPath(new URL('./transform.js', import.meta.url));

/** Jest's own default `testMatch`, which the preset keeps. */
const JEST_TESTS = ['**/__tests__/**/*.?([mc])[jt]s?(x)', '**/?(*.)+(spec|test).?([mc])[jt]s?(x)'];

/** The Jest options the preset sets: spread them into `jest.config.js`. */
export interface VibraniumPreset {
  readonly testMatch: string[];
  readonly testPathIgnorePatterns: string[];
  readonly moduleFileExtensions: string[];
  readonly extensionsToTreatAsEsm: string[];
  readonly moduleNameMapper: Record<string, string>;
  readonly transform: Record<string, [string, VibraniumOptions]>;
}

/**
 * Runs Vibranium tests as Jest tests (D338, D1101): each `*.vc.ts` module and `*.test.yaml`
 * file is a test file, each test instance a test. Jest runs it as ES modules, so it needs
 * `NODE_OPTIONS=--experimental-vm-modules`.
 */
export function vibranium(options: VibraniumOptions = {}): VibraniumPreset {
  const transformer: [string, VibraniumOptions] = [TRANSFORM, options];
  return {
    testMatch: [...JEST_TESTS, '**/*.vc.{ts,mts,js,mjs}', '**/*.test.yaml'],
    testPathIgnorePatterns: ['/node_modules/', '/\\.vibranium/'],
    moduleFileExtensions: ['js', 'mjs', 'cjs', 'ts', 'mts', 'json', 'yaml'],
    extensionsToTreatAsEsm: ['.ts', '.mts', '.yaml'],
    // TypeScript's NodeNext imports name the `.js` file a `.ts` file becomes.
    moduleNameMapper: { '^(\\.{1,2}/.*)\\.js$': '$1' },
    transform: {
      '\\.vc\\.m?js$': transformer,
      '\\.test\\.yaml$': transformer,
      '\\.m?ts$': transformer,
    },
  };
}
