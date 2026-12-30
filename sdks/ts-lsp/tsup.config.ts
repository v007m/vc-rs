import { defineConfig } from 'tsup';

// CommonJS, so it loads the plugin's shared worker (a CommonJS subpath) with `require` (D1880).
export default defineConfig({
  entry: { cli: 'src/cli.ts' },
  format: ['cjs'],
  shims: true,
  clean: true,
  sourcemap: true,
  target: 'node22',
});
