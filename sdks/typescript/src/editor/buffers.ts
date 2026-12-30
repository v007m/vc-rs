import { findPackageJSON, registerHooks, stripTypeScriptTypes } from 'node:module';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { Script } from 'node:vm';

/** An editor's unsaved texts, by project path (`/`-separated, relative to the root). */
export type Buffers = Readonly<Record<string, string>>;

/** The URLs Node may load a file at: the path as given and, when it exists, its real path. */
function urlsOf(file: string): string[] {
  let real = file;
  try {
    real = realpathSync(file);
  } catch {
    // A file that is gone is not loaded: the modules are found on disk.
  }
  return [...new Set([pathToFileURL(file).href, pathToFileURL(real).href])];
}

/** The files whose format Node detects from their syntax when the package has no `type`. */
const DETECTED = /\.[jt]s$/;

/** A format Node may detect: CommonJS or ES module, of JavaScript or TypeScript. */
const DETECTABLE = /^(commonjs|module)(-typescript)?$/;

/** The errors compiling as CommonJS that make Node load a file as an ES module instead. */
const MODULE_SYNTAX = new Set([
  'Cannot use import statement outside a module',
  "Unexpected token 'export'",
  "Cannot use 'import.meta' outside a module",
  'await is only valid in async functions and the top level bodies of modules',
]);

/** The `type` of the package a file is in, as Node finds it; undefined when it has none. */
function packageType(url: string): unknown {
  try {
    const found = findPackageJSON(url);
    if (found === undefined) return undefined;
    return (JSON.parse(readFileSync(found, 'utf8')) as { type?: unknown }).type;
  } catch {
    return undefined;
  }
}

/** Whether JavaScript has syntax only an ES module allows, by Node's own test. */
function hasModuleSyntax(js: string): boolean {
  try {
    new Script(`(function (exports, require, module, __filename, __dirname) {${js}\n})`);
    return false;
  } catch (error) {
    return error instanceof Error && MODULE_SYNTAX.has(error.message);
  }
}

/**
 * A buffer's format: what Node gives the file on disk, except that in a package with no `type`
 * Node detects a `.js` or `.ts` file's format from its syntax, so the buffer's own text decides;
 * the disk's format is only a hint then.
 */
export function bufferFormat(url: string, source: string, hint: string | null | undefined) {
  const detects =
    typeof hint === 'string' &&
    DETECTABLE.test(hint) &&
    DETECTED.test(fileURLToPath(url)) &&
    packageType(url) === undefined;
  if (!detects) return hint;
  const typescript = hint.endsWith('-typescript');
  try {
    const js = typescript ? stripTypeScriptTypes(source) : source;
    return `${hasModuleSyntax(js) ? 'module' : 'commonjs'}${typescript ? '-typescript' : ''}`;
  } catch {
    return hint;
  }
}

/**
 * Serves each buffer in place of its file on disk, from now on in this process, through a
 * `module.registerHooks` load hook (D1870). A buffer keeps the format Node gives the file
 * (`module-typescript` for a `.ts` file in an ESM package), or detects from its own text in a
 * package with no `type` (`bufferFormat`), so Node strips its types and every line and column
 * holds. Only files on disk load: a buffer never saved is not a module yet.
 */
export function serveBuffers(root: string, buffers: Buffers): void {
  const texts = new Map<string, string>();
  for (const [path, text] of Object.entries(buffers)) {
    for (const url of urlsOf(resolve(root, path))) texts.set(url, text);
  }
  if (texts.size === 0) return;
  registerHooks({
    load(url, context, nextLoad) {
      const source = texts.get(url);
      if (source === undefined) return nextLoad(url, context);
      const format = bufferFormat(url, source, nextLoad(url, context).format);
      return { format, source, shortCircuit: true };
    },
  });
}
