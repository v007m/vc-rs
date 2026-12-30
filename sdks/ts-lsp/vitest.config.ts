import { defineConfig } from 'vitest/config';

// Unit tests drive the session with a fake child; the e2e talks LSP to the built server.
export default defineConfig({
  test: { environment: 'node', include: ['test/**/*.test.ts'], testTimeout: 60_000 },
});
