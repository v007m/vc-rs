import { defineConfig } from 'vitest/config';

// The tests run Vitest itself, with the plugin's build, on scratch projects and a fake `vc`.
export default defineConfig({
  test: { environment: 'node', include: ['test/**/*.test.ts'], testTimeout: 60_000 },
});
