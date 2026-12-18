import { type Action } from './actions.js';
import {
  type AiBlock,
  type AiFormat,
  type ApiBuilder,
  type ApiType,
  type PluginFormat,
  fnList,
} from './api.js';
import {
  BUILD,
  BuildContext,
  type CallbackNamer,
  type Field,
  Node,
  type Plain,
  SiteMap,
  type Valueish,
} from './node.js';
import {
  CallbackRegistry,
  type InlineAfterResponse,
  type InlineBeforeRequest,
} from './callback.js';
import { type Matcher } from './matchers.js';
import { type Auth, type Tools, type ValueMap, reasonUntil } from './request.js';
import { type CallSite, captureSite } from './site.js';
import { type TestBuilder } from './test.js';

/** A per-profile override of a file's vars. */
export interface ProfileVars {
  readonly profile: string;
  readonly vars?: ValueMap;
}

/** Which kind of definition file a builder writes. */
export type FileKind = 'test' | 'api' | 'load';

/** What a file builder gives when it is built: its node tree and the call site of each node. */
export interface BuiltFile {
  readonly kind: FileKind;
  readonly tree: Plain;
  readonly sites: SiteMap;
}

/** The base of the file builders: the keys every definition file has. A file has no `id`: its path gives it (D921). */
export abstract class FileBuilder extends Node {
  abstract readonly kind: FileKind;

  name(name: string): this {
    return this.with('name', name);
  }

  /**
   * The node tree, with the call site of each node. Inline functions get their IDs from
   * `callbacks`; a project passes its own, so IDs are unique across its files.
   */
  build(callbacks: CallbackNamer = new CallbackRegistry()): BuiltFile {
    const sites = new SiteMap();
    return { kind: this.kind, tree: this[BUILD](new BuildContext([], sites, callbacks)), sites };
  }
}

/** The keys a test file and an api file share: vars and their per-profile overrides. */
export abstract class VarsFileBuilder extends FileBuilder {
  vars(vars: ValueMap): this {
    return this.with('vars', vars, 'merge');
  }

  /** Per-profile overrides of the file's vars; later calls add more. */
  profiles(...profiles: ProfileVars[]): this {
    return this.with('profiles', profiles as unknown as Valueish, 'append');
  }
}

/** A `*.test.yaml` file. */
export class TestFileBuilder extends VarsFileBuilder {
  readonly kind = 'test';

  /** Tags added to every test; later calls add more. */
  tags(...tags: string[]): this {
    return this.with('tags', tags, 'append');
  }

  beforeAll(...actions: Action[]): this {
    return this.with('beforeAll', actions, 'append');
  }

  afterAll(...actions: Action[]): this {
    return this.with('afterAll', actions, 'append');
  }

  beforeEach(...actions: Action[]): this {
    return this.with('beforeEach', actions, 'append');
  }

  afterEach(...actions: Action[]): this {
    return this.with('afterEach', actions, 'append');
  }

  /** The tests; later calls add more. */
  tests(...tests: TestBuilder[]): this {
    return this.with('tests', tests, 'append');
  }

  skip(reason: string, until?: string): this {
    return this.with('skip', reasonUntil(reason, until));
  }

  allowFailure(reason: string | false, until?: string): this {
    return this.with('allowFailure', reason === false ? false : reasonUntil(reason, until));
  }
}

/** An `*.api.yaml` file. */
export class ApiFileBuilder extends VarsFileBuilder {
  readonly kind = 'api';

  type(type: ApiType): this {
    return this.with('type', type);
  }

  /** Prefixed to every api's path, without a trailing `/`. */
  baseUrl(url: string): this {
    return this.with('baseUrl', url);
  }

  auth(auth: Auth): this {
    return this.with('auth', auth);
  }

  headers(headers: ValueMap): this {
    return this.with('headers', headers, 'merge');
  }

  /** The OpenAPI spec this file syncs from, with the operations `vc sync` keeps. */
  openapi(source: string, options: OpenApiSource = {}): this {
    return this.with('source', { openapi: source, ...options });
  }

  /** A `graphql` file's endpoint path and schema file. */
  graphql(graphql: GraphqlEndpoint): this {
    return this.with('graphql', graphql as unknown as Valueish);
  }

  /** A `jsonrpc` file's endpoint path, `/` when unset. */
  jsonrpc(jsonrpc: JsonrpcEndpoint): this {
    return this.with('jsonrpc', jsonrpc as unknown as Valueish);
  }

  /** A `grpc` file's service, from a `.proto` file or server reflection. */
  grpc(grpc: GrpcService): this {
    return this.with('grpc', grpc as unknown as Valueish);
  }

  /** An `sse` file's stream options. */
  sse(sse: SseOptions): this {
    return this.with('sse', sse as unknown as Valueish);
  }

  /** How a looped call of any api in the file answers the model's tools; an api's and a step's
   * entries replace them by name. */
  tools(tools: Tools): this {
    return this.with('tools', tools as Valueish, 'merge');
  }

  /** How every `http` and `sse` api reads a model's answer, unless it writes its own. */
  ai(ai: AiBlock & { readonly format: AiFormat | PluginFormat }): this {
    return this.with('ai', ai as unknown as Valueish);
  }

  beforeRequest(...refs: (string | InlineBeforeRequest)[]): this {
    return this.with('beforeRequest', fnList(refs), 'append');
  }

  afterResponse(...refs: (string | InlineAfterResponse)[]): this {
    return this.with('afterResponse', fnList(refs), 'append');
  }

  /** The apis; later calls add more. */
  apis(...apis: ApiBuilder[]): this {
    return this.with('apis', apis, 'append');
  }
}

/** A `*.load.yaml` file: existing tests as a traffic mix. */
export class LoadFileBuilder extends FileBuilder {
  readonly kind = 'load';

  /** The tests and their weights; later calls add more. */
  mix(...entries: MixEntry[]): this {
    return this.with('mix', entries as unknown as Valueish, 'append');
  }

  /** The stages; users ramp from the previous stage's count. Later calls add more. */
  stages(...stages: Stage[]): this {
    return this.with('stages', stages as unknown as Valueish, 'append');
  }

  /** The pause between iterations: a duration, or a random one between `min` and `max`. */
  thinkTime(time: string | { readonly min: string; readonly max: string }): this {
    return this.with('thinkTime', time);
  }

  /** `all` evaluates every test's `expect`; `api` (the default) only the apis'. */
  expect(scope: 'api' | 'all'): this {
    return this.with('expect', scope);
  }

  /** Matchers on the scenario's metrics: `thresholds({p95: is.lt('300ms')})`. */
  thresholds(thresholds: Thresholds): this {
    return this.with('thresholds', thresholds as unknown as Valueish, 'merge');
  }

  /** Stops early when one of these thresholds is breached; later calls add more. */
  abortOn(...metrics: AbortMetric[]): this {
    return this.with('abortOn', metrics, 'append');
  }
}

/** Where `vc sync` reads an OpenAPI spec from, beyond its path. */
export interface OpenApiSource {
  readonly include?: readonly string[];
  readonly operations?: readonly string[];
  readonly headers?: Readonly<Record<string, string>>;
}

/** A GraphQL endpoint: its path and its schema file. */
export interface GraphqlEndpoint {
  readonly path?: string;
  readonly schema?: Valueish;
}

/** A JSON-RPC endpoint: the path its apis post to. */
export interface JsonrpcEndpoint {
  readonly path?: string;
}

/** A gRPC service, read from a `.proto` file or from server reflection. */
export type GrpcService =
  | { readonly service: string; readonly proto: string; readonly reflection?: boolean }
  | { readonly service: string; readonly reflection: true };

/** How an `sse` stream behaves. */
export interface SseOptions {
  readonly reconnect?: boolean;
}

/** The metrics a load threshold can name. */
export type LoadMetric = AbortMetric | 'cost';

/** The metrics `abortOn` can name: every load metric but `cost`, a total the rolling window cannot judge. */
export type AbortMetric =
  | 'p50'
  | 'p90'
  | 'p95'
  | 'p99'
  | 'max'
  | 'errorRate'
  | 'rps'
  | 'iterations'
  | 'firstTokenP50'
  | 'firstTokenP95'
  | 'firstTokenP99'
  | 'perTokenP95'
  | 'outputTokens';

/** Matchers on load metrics, such as `{p95: is.lt('300ms'), errorRate: is.lt(0.01)}`. */
export type Thresholds = { readonly [metric in LoadMetric]?: Matcher };

/** One test of a load mix. */
export interface MixEntry {
  readonly test: string;
  readonly weight: number;
  readonly thresholds?: Thresholds;
}

/** One load stage: the users at its end, and how long it lasts. */
export interface Stage {
  readonly duration: string;
  readonly users: number;
}

function start<T>(Ctor: new (fields: readonly Field[], site: CallSite) => T, name?: string): T {
  const site = captureSite();
  return new Ctor(name === undefined ? [] : [{ key: 'name', value: name, site }], site);
}

/** A test file. Its source is the module that calls this, such as `services/users/crud.vc.ts`. */
export const testFile = (name?: string): TestFileBuilder => start(TestFileBuilder, name);
/** An api file. Its source is the module that calls this, such as `services/users/users.vc.ts`. */
export const apiFile = (name?: string): ApiFileBuilder => start(ApiFileBuilder, name);
/** A load file. Its source is the module that calls this, such as `load/checkout/peak.vc.ts`. */
export const loadFile = (name?: string): LoadFileBuilder => start(LoadFileBuilder, name);
