import { defineConfig } from 'vitest/config';

// Unit tests drive a real language service with a fake worker; the e2e drives a real tsserver.
export default defineConfig({
  test: { environment: 'node', include: ['test/**/*.test.ts'], testTimeout: 60_000 },
});
