import { registerHooks } from 'node:module';
import { realpathSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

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

/**
 * Serves each buffer in place of its file on disk, from now on in this process, through a
 * `module.registerHooks` load hook (D1870). A buffer keeps the format Node gives the file
 * (`module-typescript` for a `.ts` file in an ESM package), so Node strips its types and every
 * line and column holds. Only files on disk load: a buffer never saved is not a module yet.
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
      return { format: nextLoad(url, context).format, source, shortCircuit: true };
    },
  });
}
