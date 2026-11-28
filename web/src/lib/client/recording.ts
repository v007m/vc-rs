import type { InitChoices } from '#lib/onboarding/port.ts';
import type { AdhocRequest } from './seams.ts';

/** The URL `request` goes to, with its query rows added; none unless it is a full http(s) URL. */
function target(request: AdhocRequest): URL | undefined {
  if (request.type !== 'http') return undefined;
  let url: URL;
  try {
    url = new URL(request.url);
  } catch {
    return undefined;
  }
  if (url.protocol !== 'http:' && url.protocol !== 'https:') return undefined;
  for (const [name, value] of request.query) url.searchParams.append(name, value);
  return url;
}

/** Whether `request` can be saved as an api: an HTTP request to a full http(s) URL. */
export function savable(request: AdhocRequest): boolean {
  return target(request) !== undefined;
}

/** The host `request` goes to, which its import keeps though the project has no api there. */
export function hostOf(request: AdhocRequest): string | undefined {
  return target(request)?.hostname;
}

/** `text` with its `${name}` placeholders as typed: a URL percent-encodes their `$`, `{` and `}`. */
function placeholders(text: string): string {
  return text.replace(
    /(?:\$|%24)%7B(.*?)%7D/gi,
    (_, name: string) => `\${${decodeURIComponent(name)}}`,
  );
}

/** Whether `body` reads as JSON. */
function json(body: string): boolean {
  try {
    JSON.parse(body);
    return true;
  } catch {
    return false;
  }
}

const harPair = ([name, value]: readonly [string, string]) => ({ name, value });

/** The HAR 1.2 entry's request: `request` as the browser would have sent it. */
function harRequest(request: AdhocRequest, url: URL) {
  const typed = request.headers.find(([name]) => name.toLowerCase() === 'content-type');
  const body = request.body;
  return {
    method: request.method || 'GET',
    url: placeholders(url.href),
    httpVersion: 'HTTP/1.1',
    cookies: [],
    headers: request.headers.map(harPair),
    queryString: [...url.searchParams].map(harPair),
    ...(body === undefined
      ? {}
      : {
          postData: {
            mimeType: typed?.[1] ?? (json(body) ? 'application/json' : 'text/plain'),
            text: body,
          },
        }),
    headersSize: -1,
    bodySize: body === undefined ? 0 : new TextEncoder().encode(body).length,
  };
}

/** No response was recorded: the import writes the request only. */
const unrecorded = {
  status: 0,
  statusText: '',
  httpVersion: 'HTTP/1.1',
  cookies: [],
  headers: [],
  content: { size: 0, mimeType: 'application/json' },
  redirectURL: '',
  headersSize: -1,
  bodySize: -1,
};

/**
 * `request` as a HAR 1.2 recording of one exchange, which the engine's HAR import merges into
 * the api file for its host and strips of secrets (D760); none when it cannot be saved.
 */
export function harOf(request: AdhocRequest): string | undefined {
  const url = target(request);
  if (!url) return undefined;
  const entry = {
    startedDateTime: new Date(0).toISOString(),
    time: 0,
    request: harRequest(request, url),
    response: unrecorded,
    cache: {},
    timings: { send: 0, wait: 0, receive: 0 },
  };
  const creator = { name: 'Vibranium', version: '2' };
  return JSON.stringify({ log: { version: '1.2', creator, entries: [entry] } });
}

/** Host labels that name no service. */
const generic = new Set(['www', 'api', 'app', 'gateway']);

/** A lower-case word from `text`, or none when it holds no letter. */
function word(text: string | undefined): string {
  const cleaned = (text ?? '').toLowerCase().replace(/[^a-z0-9]/g, '');
  return /^[a-z]/.test(cleaned) ? cleaned : '';
}

/** The service a request's host suggests: `api.shop.io` → `shop`, `localhost/users` → `users`. */
function serviceOf(url: URL): string {
  const labels = url.hostname.split('.');
  const local = labels.length === 1 || /^[\d.]+$/.test(url.hostname);
  if (local) return word(url.pathname.split('/').find(Boolean));
  const named = labels.slice(0, -1).find((label) => !generic.has(label));
  return word(named);
}

/** The project setup's answers a request suggests: its service, and its origin as the base URL. */
export function suggestedSetup(request: AdhocRequest): Partial<InitChoices> {
  const url = target(request);
  if (!url) return { sample: false };
  return { service: serviceOf(url), baseUrl: url.origin, sample: false };
}
