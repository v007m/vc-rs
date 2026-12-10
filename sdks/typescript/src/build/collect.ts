import { readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { pathToFileURL } from 'node:url';
import { FileBuilder } from '../builders/files.js';

/** A code test module: `*.vc.ts`, `.mts`, `.cts`, `.js`, `.mjs` or `.cjs` (D335). */
export const CODE_TEST = /\.vc\.[cm]?[jt]s$/;

/**
 * The code test modules under `root`, as sorted project paths. `node_modules` and folders whose
 * name starts with a dot (`.git`, `.vibranium`) are skipped, as the source walker skips them.
 */
export function findModules(root: string): string[] {
  const found: string[] = [];
  const walk = (dir: string): void => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      if (entry.name.startsWith('.') || entry.name === 'node_modules') continue;
      const path = join(dir, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.isFile() && CODE_TEST.test(entry.name)) {
        found.push(relative(root, path).split(sep).join('/'));
      }
    }
  };
  walk(root);
  return found.sort();
}

/** The file builders a loaded module exports, each once, in export order. */
export function buildersOf(module: unknown): FileBuilder[] {
  return [...new Set(Object.values(module as Record<string, unknown>))].filter(
    (value): value is FileBuilder => value instanceof FileBuilder,
  );
}

/** The file builders a module exports, each once, in export order. */
export async function loadModule(root: string, path: string): Promise<FileBuilder[]> {
  return buildersOf(await import(pathToFileURL(join(root, path)).href));
}
