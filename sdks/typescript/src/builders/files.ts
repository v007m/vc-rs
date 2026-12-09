import { type Action } from './actions.js';
import { type ApiBuilder, type ApiType, fnList } from './api.js';
import {
  BUILD,
  BuildContext,
  type Field,
  Node,
  type Plain,
  SiteMap,
  type Valueish,
} from './node.js';
import { type Auth, type ValueMap, reasonUntil } from './request.js';
import { type CallSite, captureSite } from './site.js';
import { type TestBuilder } from './test.js';

/** A per-profile override of a file's vars. */
export interface ProfileVars {
  readonly id: string;
  readonly vars: ValueMap;
}

/** Which kind of definition file a builder writes. */
export type FileKind = 'test' | 'api';

/** What a file builder gives when it is built: its node tree and the call site of each node. */
export interface BuiltFile {
  readonly kind: FileKind;
  readonly tree: Plain;
  readonly sites: SiteMap;
}

/** The base of the file builders: the keys a test file and an api file share. */
export abstract class FileBuilder extends Node {
  abstract readonly kind: FileKind;

  /** The file ID, which must match the path (D139); usually left out. */
  id(id: string): this {
    return this.with('id', id);
  }

  name(name: string): this {
    return this.with('name', name);
  }

  vars(vars: ValueMap): this {
    return this.with('vars', vars, 'merge');
  }

  /** Per-profile overrides of the file's vars; later calls add more. */
  profiles(...profiles: ProfileVars[]): this {
    return this.with('profiles', profiles as unknown as Valueish, 'append');
  }

  /** The node tree, with the call site of each node. */
  build(): BuiltFile {
    const sites = new SiteMap();
    return { kind: this.kind, tree: this[BUILD](new BuildContext([], sites)), sites };
  }
}

/** A `*.test.yaml` file. */
export class TestFileBuilder extends FileBuilder {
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
export class ApiFileBuilder extends FileBuilder {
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

  /** The OpenAPI spec this file syncs from. */
  openapi(source: string): this {
    return this.with('source', { openapi: source });
  }

  beforeRequest(...refs: string[]): this {
    return this.with('beforeRequest', fnList(refs), 'append');
  }

  afterResponse(...refs: string[]): this {
    return this.with('afterResponse', fnList(refs), 'append');
  }

  /** The apis; later calls add more. */
  apis(...apis: ApiBuilder[]): this {
    return this.with('apis', apis, 'append');
  }
}

function start<T>(Ctor: new (fields: readonly Field[], site: CallSite) => T, name?: string): T {
  const site = captureSite();
  return new Ctor(name === undefined ? [] : [{ key: 'name', value: name, site }], site);
}

/** A test file. Its source is the module that calls this, such as `services/users/crud.vc.ts`. */
export const testFile = (name?: string): TestFileBuilder => start(TestFileBuilder, name);
/** An api file. Its source is the module that calls this, such as `services/users/users.vc.ts`. */
export const apiFile = (name?: string): ApiFileBuilder => start(ApiFileBuilder, name);
