import { fileURLToPath } from 'node:url';

/** Where a builder call was written: an absolute file path, with a 1-based line and column. */
export interface CallSite {
  readonly file: string;
  readonly line: number;
  readonly column: number;
}

/** `at fn (path:line:col)`; the path may hold spaces, so `:line:col` at the end anchors it. */
const IN_PARENS = /\(((?:file:\/\/)?[^()]+):(\d+):(\d+)\)$/;
/** `at path:line:col`, a frame with no function name. */
const BARE = /^at (?:async )?((?:file:\/\/)?[^()]+):(\d+):(\d+)$/;

/**
 * The SDK's own code folders. Both count, as a runner that inlines a linked SDK maps its `dist/`
 * frames back to `src/` through the source maps.
 */
function sdkFolders(): readonly string[] {
  const here = fileURLToPath(import.meta.url);
  const marks = ['/src/', '/dist/', '\\src\\', '\\dist\\'].map(
    (m) => [m, here.lastIndexOf(m)] as const,
  );
  const [mark, at] = marks.reduce((best, next) => (next[1] > best[1] ? next : best));
  if (at < 0) return [here];
  const sep = mark.charAt(0);
  const root = here.slice(0, at);
  return [`${root}${sep}src${sep}`, `${root}${sep}dist${sep}`];
}

const SDK_FOLDERS = sdkFolders();

/** A stack line's file, line and column, or `undefined` for a frame that names no file. */
export function parseFrame(line: string): CallSite | undefined {
  const frame = line.trim();
  const match = IN_PARENS.exec(frame) ?? BARE.exec(frame);
  if (!match?.[1] || match[1].startsWith('node:')) return undefined;
  const raw = match[1];
  const file = raw.startsWith('file://') ? fileURLToPath(raw) : raw;
  return { file, line: Number(match[2]), column: Number(match[3]) };
}

/** The first stack frame outside the SDK: the user's builder call. */
export function captureSite(): CallSite {
  const limit = Error.stackTraceLimit;
  Error.stackTraceLimit = 64;
  const stack = new Error().stack ?? '';
  Error.stackTraceLimit = limit;
  for (const line of stack.split('\n').slice(1)) {
    const site = parseFrame(line);
    if (site && !SDK_FOLDERS.some((folder) => site.file.startsWith(folder))) return site;
  }
  return { file: '<unknown>', line: 0, column: 0 };
}

/** `file:line:col`, with the file relative to `root` when it lies under it. */
export function formatSite(site: CallSite, root?: string): string {
  const file =
    root && site.file.startsWith(root.endsWith('/') ? root : `${root}/`)
      ? site.file.slice(root.length).replace(/^[/\\]/, '')
      : site.file;
  return `${file}:${site.line}:${site.column}`;
}
