import type { CallOutput } from './port.ts';
import { parseResponse } from './response.ts';

/** The file ID of `api` (`<fileId>#<id>`, D138): what `scratchpad:<fileId>` imports (D1690). */
export function fileIdOf(api: string): string {
  return api.split('#', 1)[0] ?? api;
}

/** Where Save to project… lands once the shell has opened the project (D1690). */
export function toProjectView(api: string): string {
  return `/client?import=scratchpad&only=${encodeURIComponent(fileIdOf(api))}`;
}

/** The response body of `output` as a file: JSON pretty-printed, text as it came. */
export function bodyFile(
  output: CallOutput | undefined,
): { name: string; text: string } | undefined {
  const body = parseResponse(output?.responseJson)?.body;
  if (body === undefined) return undefined;
  if (typeof body === 'string') return { name: 'response.txt', text: body };
  return { name: 'response.json', text: `${JSON.stringify(body, null, 2)}\n` };
}

/** Hands `text` to the browser as a download named `name`. */
export function download(file: Readonly<{ name: string; text: string }>): void {
  const url = URL.createObjectURL(new Blob([file.text], { type: 'application/octet-stream' }));
  const link = Object.assign(document.createElement('a'), { href: url, download: file.name });
  link.click();
  URL.revokeObjectURL(url);
}
