// Writes the expected YAML for each tree in a corpus with the TypeScript SDK's emitter (D1113).
// Usage, from sdks/python: mise exec -- node scripts/emit_corpus.mjs <trees.json> <out.json>
// The emitter is imported from sdks/typescript/src through Node's type stripping, so the
// corpus always follows the TypeScript SDK as it is.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { fileURLToPath } from 'node:url';

// Type-only imports pull in modules that strip-only mode cannot load; they carry no code.
const TYPE_ONLY = /^import \{(?:\s*type [\w$]+,?)+\s*\} from '[^']+';$/gm;

registerHooks({
  load(url, context, next) {
    const result = next(url, context);
    if (!url.endsWith('.ts')) return result;
    return { ...result, source: String(result.source).replace(TYPE_ONLY, '') };
  },
  resolve(specifier, context, next) {
    if (specifier.startsWith('.') && specifier.endsWith('.js') && context.parentURL) {
      const ts = new URL(specifier.replace(/\.js$/, '.ts'), context.parentURL);
      if (existsSync(fileURLToPath(ts))) return next(ts.href, context);
    }
    return next(specifier, context);
  },
});

const { emitYaml } = await import('../../typescript/src/yaml/emit.ts');
const [, , input, output] = process.argv;
const trees = JSON.parse(readFileSync(input, 'utf8'));
const cases = trees.map((tree) => ({ tree, yaml: emitYaml(tree) }));
writeFileSync(output, `${JSON.stringify(cases, null, 1)}\n`);
