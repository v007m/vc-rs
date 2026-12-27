import type { Client } from '@connectrpc/connect';
import {
  DefinitionKind,
  type CallResponse,
  type EngineService,
  type FileChange as GenFileChange,
} from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { checkLine, exchangeLine } from '#lib/api/results.ts';
import { wireEdits, type PointerEdit } from '#lib/settings/configEdits.ts';
import { editedOf, type Edited } from '#lib/settings/configForm.svelte.ts';
import type { ConfigValue } from '#lib/settings/port.ts';
import type { CheckLine, ExchangeLine } from '#lib/results/types.ts';
import { Protocol, type Exchange } from '#lib/gen/vibranium/results/v1/results_pb.ts';

/** An api the client can call, with the names of the vars it declares. */
export type ApiInfo = Readonly<{ id: string; name: string; path: string; vars: readonly string[] }>;

/** A flow test: a test whose `steps` call apis in order (R43). */
export type FlowInfo = Readonly<{ id: string; name: string; steps: number }>;

/**
 * Pointer edits to an api's or test's file, made over it as it was opened; a call sends them
 * unsaved, and `editFile` previews or writes them.
 */
export type ApiDraft = Readonly<{ path: string; digest: string; edits: readonly PointerEdit[] }>;

/** One ad hoc call, as `vc call` takes it, with the api as the form edited it. */
export type CallInput = Readonly<{
  api: string;
  /** `name=value`, in order, like `--var`. */
  vars: readonly string[];
  keep: boolean;
  draft?: ApiDraft;
}>;

/** A header the api is sent with that it does not write itself; `value` masked. */
export type InheritedHeader = Readonly<{ name: string; value: string; from: string }>;

/** The auth an api is sent with, by name; never its token or secret values. */
export type ApiAuthInfo = Readonly<{
  id: string;
  type: string;
  tokenUrl: string;
  secrets: readonly string[];
}>;

/**
 * An api or test as its file writes it (`node`, secrets masked), where it sits (`pointer`,
 * `/apis/2` or `/tests/0`) and the digest its edits go over.
 */
export type WrittenDefinition = Readonly<{
  path: string;
  pointer: string;
  digest: string;
  node: Readonly<Record<string, unknown>>;
}>;

/**
 * What a call adds to an api: each var's layers, the inherited headers, the auth and the call
 * as curl, without the auth, which a comment line names.
 */
export type ExplainedApi = Readonly<{
  vars: readonly ConfigValue[];
  headers: readonly InheritedHeader[];
  auth?: ApiAuthInfo;
  curl: string;
  notices: readonly string[];
}>;

/** A value the api's `save` took from the response: `from` as written, `value` masked. */
export type SavedLine = Readonly<{ name: string; from: string; value: string }>;

/** How the response came over the wire: its size, protocol and whether a connection was reused. */
export type WireInfo = Readonly<{ size: number; protocol?: string; reused: boolean }>;

/**
 * What a call gave back; `responseJson` is the masked `status`/`headers`/`body` value, and
 * `exchange` the request as sent and the response with its timing, absent when none came.
 */
export type CallOutput = Readonly<{
  exit: number;
  text: string;
  notices: readonly string[];
  responseJson?: string;
  exchange?: ExchangeLine;
  wire?: WireInfo;
  checks: readonly CheckLine[];
  saved: readonly SavedLine[];
}>;

/**
 * A call saved as a test expecting its status and the named body fields at the values its
 * response held (D176); the engine reads them from `responseJson`, it does not call again.
 */
export type SaveCallInput = Readonly<{
  testId: string;
  api: string;
  vars: readonly string[];
  responseJson?: string;
  fields: readonly string[];
}>;

/** One file an engine change touches; `before` is empty for a new file. */
export type FileChange = Readonly<{
  path: string;
  before: string;
  after: string;
  movedFrom?: string;
}>;

/** What an import did or would do; `titles` also name what it could not carry over. */
export type ChangesOutput = Readonly<{ files: readonly FileChange[]; titles: readonly string[] }>;

/** The test a call was saved as. */
export type SavedTest = Readonly<{ id: string; path: string; titles: readonly string[] }>;

/** A HAR import; `write: false` previews it, `true` writes it. */
/** A HAR import; `hosts` are kept though they are third-party to the project. */
export type HarInput = Readonly<{
  source: string;
  flow?: string;
  write: boolean;
  hosts?: readonly string[];
  /** The importer: `har` unless said; `vibranium` reads `scratchpad:<fileId>` (D1690). */
  kind?: 'har' | 'vibranium';
  /** The full IDs of the apis to copy (`github#listRepos`); all when empty. */
  only?: readonly string[];
}>;

/** What the API client asks of the engine; `enginePort` serves it from the engine client. */
export interface ClientPort {
  apis(): Promise<ApiInfo[]>;
  flows(): Promise<FlowInfo[]>;
  call(input: CallInput): Promise<CallOutput>;
  readDefinition(id: string): Promise<WrittenDefinition>;
  /** `api` as a call with `vars` and `draft` would send it. */
  explainApi(api: string, vars: readonly string[], draft?: ApiDraft): Promise<ExplainedApi>;
  editFile(draft: ApiDraft, write: boolean): Promise<Edited>;
  saveCallAsTest(input: SaveCallInput): Promise<SavedTest>;
  importHar(input: HarInput): Promise<ChangesOutput>;
  /** Makes the api file `services/<id>/<id>.api.yaml`, a new collection, and gives its path. */
  createCollection(id: string): Promise<string>;
}

type EngineClient = Pick<
  Client<typeof EngineService>,
  | 'listDefinitions'
  | 'call'
  | 'readDefinition'
  | 'explainApi'
  | 'editFile'
  | 'saveCallAsTest'
  | 'import'
  | 'createFile'
>;

function parsed(json: string): Readonly<Record<string, unknown>> {
  const node: unknown = JSON.parse(json);
  return typeof node === 'object' && node !== null && !Array.isArray(node) ? { ...node } : {};
}

/** A file change as the engine sends it, `before` empty for a new file. */
export function fileChange(file: GenFileChange): FileChange {
  const { path, before = '', after, movedFrom } = file;
  return movedFrom === undefined ? { path, before, after } : { path, before, after, movedFrom };
}

/** The port over the engine client: a flow is a test with steps (R43). */
const protocols: Readonly<Partial<Record<Protocol, string>>> = {
  [Protocol.HTTP1]: 'HTTP/1.1',
  [Protocol.HTTP2]: 'HTTP/2',
};

function wire(exchange: Exchange): WireInfo {
  const protocol = protocols[exchange.protocol];
  const info = { size: Number(exchange.wireSize), reused: exchange.connectionReused };
  return protocol === undefined ? info : { ...info, protocol };
}

/** The engine's answer to a call as the Client shows it. */
export function callOutput(out: CallResponse): CallOutput {
  const { exit, text, notices, responseJson, exchange } = out;
  return {
    exit,
    text,
    notices,
    checks: out.checks.map(checkLine),
    saved: out.saved.map(({ name, from, value }) => ({ name, from, value })),
    ...(responseJson === undefined ? {} : { responseJson }),
    ...(exchange === undefined ? {} : { exchange: exchangeLine(exchange), wire: wire(exchange) }),
  };
}

export function enginePort(client: EngineClient): ClientPort {
  return {
    async apis() {
      const { definitions } = await client.listDefinitions({ kind: DefinitionKind.APIS });
      return definitions.map((d) => ({
        id: d.id,
        name: d.name ?? d.id,
        path: d.path,
        vars: d.vars,
      }));
    },
    async flows() {
      const { definitions } = await client.listDefinitions({ kind: DefinitionKind.TESTS });
      return definitions
        .filter((d) => d.steps > 0)
        .map((d) => ({ id: d.id, name: d.name ?? d.id, steps: d.steps }));
    },
    async call({ api, vars, keep, draft }) {
      const sent = draft && { ...draft, edits: wireEdits(draft.edits) };
      return callOutput(await client.call({ api, vars: [...vars], keep, draft: sent }));
    },
    async readDefinition(id) {
      const { path, pointer, digest, json } = await client.readDefinition({ id });
      return { path, pointer, digest, node: parsed(json) };
    },
    async explainApi(api, vars, draft) {
      const sent = draft && { ...draft, edits: wireEdits(draft.edits) };
      const out = await client.explainApi({ api, vars: [...vars], draft: sent });
      const { curl, notices, auth } = out;
      const values = out.vars.map(({ key, layers }) => ({
        key,
        layers: layers.map(({ value, source }) => ({ value, source })),
      }));
      const headers = out.headers.map(({ name, value, from }) => ({ name, value, from }));
      const info = auth && {
        id: auth.id,
        type: auth.type,
        tokenUrl: auth.tokenUrl,
        secrets: auth.secrets,
      };
      const explained = { vars: values, headers, curl, notices };
      return info ? { ...explained, auth: info } : explained;
    },
    async editFile({ path, digest, edits }, write) {
      return editedOf(await client.editFile({ path, digest, edits: wireEdits(edits), write }));
    },
    async saveCallAsTest({ testId, api, vars, responseJson, fields }) {
      const { id, path, titles } = await client.saveCallAsTest({
        id: testId,
        api,
        vars: [...vars],
        responseJson,
        fields: [...fields],
      });
      return { id, path, titles };
    },
    async importHar({ source, flow, write, hosts = [], kind = 'har', only = [] }) {
      const keep = { hosts: [...hosts], assets: false };
      const { files, titles } = await client.import({
        kind,
        source,
        flow,
        write,
        keep,
        only: [...only],
      });
      return { files: files.map(fileChange), titles };
    },
    async createCollection(id) {
      const { digest } = await client.createFile({ kind: 'api', id, write: false });
      return (await client.createFile({ kind: 'api', id, write: true, expectedDigest: digest }))
        .path;
    },
  };
}
