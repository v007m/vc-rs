import { type InlineAfterResponse, type InlineBeforeRequest, hookRef } from './callback.js';
import { type Field, type Valueish } from './node.js';
import { RequestNode, type ValueMap } from './request.js';
import { captureSite } from './site.js';
import { type Matcher } from './matchers.js';

export type HttpMethod = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'HEAD' | 'OPTIONS';
export type ApiType = 'http' | 'graphql' | 'sse' | 'websocket' | 'grpc' | 'jsonrpc';
export type AiFormat =
  'openai-chat' | 'openai-responses' | 'anthropic' | 'gemini' | 'custom' | 'openai-embeddings';

/** Where a `custom` answer's parts sit in the body, as `body.match` paths. */
export interface AiPaths {
  readonly text: string;
  readonly finishReason?: string;
  readonly contexts?: string;
  readonly model?: string;
  /** An embeddings answer's vectors, one list of numbers per text. */
  readonly vectors?: string;
  readonly toolCalls?: {
    readonly each: string;
    readonly name: string;
    readonly args: string;
    readonly id?: string;
  };
  readonly usage?: {
    readonly inputTokens?: string;
    readonly outputTokens?: string;
    readonly cachedTokens?: string;
    readonly cacheWriteTokens?: string;
    readonly reasoningTokens?: string;
  };
}

/** A format a format plugin adds, by the name its manifest gives it (D1442). */
export type PluginFormat = string & { readonly __pluginFormat: true };

/** A format plugin's format for `ai.format`: `pluginFormat('gemini-array')`. Any name passes
 * here; `vc check` knows it once `vc plugin add` records the plugin (V2302 before). */
export const pluginFormat = (name: string): PluginFormat => name as PluginFormat;

/** An `ai` block: the answer's format, the price key, and a `custom` body's `paths`. */
export interface AiBlock {
  readonly format?: AiFormat | PluginFormat;
  readonly price?: string;
  readonly paths?: AiPaths;
}

/** Transport retry of one request (`http.retry`). */
export type HttpRetry =
  | number
  | {
      readonly max: number;
      readonly on?: readonly (number | string)[];
      readonly methods?: readonly HttpMethod[];
      readonly backoff?: Valueish;
    };

/** `beforeRequest`/`afterResponse` entries: hook references, or inline functions (D340). */
const fnList = (refs: readonly (string | InlineBeforeRequest | InlineAfterResponse)[]): Valueish =>
  refs.map((ref) => ({ script: hookRef(ref) }));

/** One api of a `*.api.yaml` file. */
export class ApiBuilder extends RequestNode {
  type(type: ApiType): this {
    return this.with('type', type);
  }

  method(method: HttpMethod): this {
    return this.with('method', method);
  }

  /** Appended to the file's `baseUrl`: `path('/users/${v('userId')}')`. */
  path(path: string): this {
    return this.with('path', path);
  }

  /** A `GET`: the default, so only `path` is written, and a method set before is dropped. */
  get(path: string): this {
    return this.withAll(
      [
        ['method', undefined, 'replace'],
        ['path', path, 'replace'],
      ],
      captureSite(),
    );
  }

  post(path: string): this {
    return this.method('POST').path(path);
  }

  put(path: string): this {
    return this.method('PUT').path(path);
  }

  patch(path: string): this {
    return this.method('PATCH').path(path);
  }

  delete(path: string): this {
    return this.method('DELETE').path(path);
  }

  /** Transport retry for this api (`http.retry`). */
  httpRetry(retry: HttpRetry): this {
    return this.with('http', { retry }, 'merge');
  }

  /** The statuses on which `save` applies. */
  saveOn(status: number | string | readonly (number | string)[] | Matcher): this {
    return this.with('saveOn', status as Valueish);
  }

  effect(effect: 'read' | 'change' | 'delete'): this {
    return this.with('effect', effect);
  }

  /** How to undo a successful call: `cleanup('delete', {userId: body('$.id')})`. */
  cleanup(api: string, vars?: ValueMap): this {
    return this.with('cleanup', { call: api, vars });
  }

  operationId(id: string): this {
    return this.with('operationId', id);
  }

  /** Request hooks, `path#export`; later calls add more. */
  beforeRequest(...refs: (string | InlineBeforeRequest)[]): this {
    return this.with('beforeRequest', fnList(refs), 'append');
  }

  afterResponse(...refs: (string | InlineAfterResponse)[]): this {
    return this.with('afterResponse', fnList(refs), 'append');
  }

  deprecated(deprecated = true): this {
    return this.with('deprecated', deprecated);
  }

  /** A `graphql` api's operation: its document (text or `file('…')`), name and variables. */
  graphql(document: Valueish, options: GraphqlOperation = {}): this {
    return this.with('graphql', { document, ...options });
  }

  /** A `jsonrpc` api's method, sent as written, and its params (a map or a list). */
  jsonrpc(method: string, params?: Valueish): this {
    return this.with('jsonrpc', params === undefined ? { method } : { method, params });
  }

  /** A `grpc` api's method on the file's service. */
  grpc(rpc: string): this {
    return this.with('grpc', { rpc });
  }

  /** This api's `sse` options, over the file's. */
  sse(sse: { readonly reconnect?: boolean }): this {
    return this.with('sse', sse);
  }

  /** How a model's answer is read, key by key over the file's; `ai(false)` reads none. */
  ai(ai: AiBlock | false): this {
    return this.with('ai', ai as unknown as Valueish);
  }
}

/** A GraphQL operation's name and variables, beside its document. */
export interface GraphqlOperation {
  readonly operationName?: string;
  readonly variables?: Valueish;
}

/** An api: `api('create', 'Create a user').post('/users')`. */
export function api(id: string, name?: string): ApiBuilder {
  const site = captureSite();
  const fields: Field[] = [{ key: 'id', value: id, site }];
  if (name !== undefined) fields.push({ key: 'name', value: name, site });
  return new ApiBuilder(fields, site);
}

export { fnList };
