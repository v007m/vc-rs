import type { Toasts } from '#lib/ui/toasts.svelte.ts';
import { bodyFile, download } from './bar.ts';
import type { ClientPort } from './port.ts';
import { harOf, hostOf } from './recording.ts';
import type { AdhocRequest } from './seams.ts';
import type { ClientSession } from './session.svelte.ts';
import { message } from './tab.svelte.ts';

/** The front tab as `curl`, from the engine's explain; credentials stay placeholders (D1716). */
async function curl(client: ClientSession, toasts: Toasts): Promise<string | undefined> {
  const tab = client.tab;
  if (tab?.kind === 'scratch') {
    const got = await tab.explain();
    if (got.available) return got.value;
    toasts.show(got.reason, 'error');
    return undefined;
  }
  return (await client.explain()) ? client.request?.explained?.curl : undefined;
}

/** Send ▾ › Copy as cURL. */
export async function copyCurl(client: ClientSession, toasts: Toasts): Promise<void> {
  try {
    const text = await curl(client, toasts);
    if (text === undefined) return;
    await navigator.clipboard.writeText(text);
    toasts.show('Copied as cURL, with placeholders for credentials.');
  } catch (error) {
    toasts.show(message(error), 'error');
  }
}

/** Send ▾ › Send and download: sends, then hands the body to the browser as a file. */
export async function sendAndDownload(client: ClientSession, toasts: Toasts): Promise<void> {
  await client.send();
  const tab = client.tab;
  const file = bodyFile(tab?.kind === 'scratch' ? tab.output : client.result?.output);
  if (file) download(file);
  else if (!client.error) toasts.show('The response has no body to download.');
}

/** What Save would write for a scratch request: the HAR import's preview of the api file. */
export async function savePreview(
  port: Pick<ClientPort, 'importHar'>,
  request: AdhocRequest,
): Promise<string> {
  const source = harOf(request);
  const host = hostOf(request);
  if (!source || !host) return '';
  const { files } = await port.importHar({ source, write: false, hosts: [host] });
  return (files.find((f) => f.path.endsWith('.api.yaml')) ?? files[0])?.after ?? '';
}
