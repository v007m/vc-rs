import { defineConfig } from 'tsup';

// CommonJS, as tsserver loads a plugin with `require` and calls what it exports (D1878).
export default defineConfig({
  entry: { index: 'src/index.ts', worker: 'src/worker/index.ts' },
  format: ['cjs'],
  cjsInterop: true,
  splitting: true,
  dts: true,
  clean: true,
  sourcemap: true,
  target: 'node22',
});
