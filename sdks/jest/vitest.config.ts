import { defineConfig } from 'vitest/config';

// The tests run Jest itself, with the preset's build, on scratch projects and a fake `vc`.
export default defineConfig({
  test: { environment: 'node', include: ['test/**/*.test.ts'], testTimeout: 60_000 },
});
