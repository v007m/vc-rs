import { defineConfig } from 'vitest/config';

// Unit tests drive the SDK against a fake sidecar; the VC_E2E suite drives a real `vc sdk serve`.
export default defineConfig({
  test: { environment: 'node', include: ['test/**/*.test.ts'] },
});
