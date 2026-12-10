import { spawn, type ChildProcess } from 'node:child_process';
import { type DescMessage, type MessageJsonType, fromJson } from '@bufbuild/protobuf';
import {
  type CallRequestJson,
  type CallResponseJson,
  CallResponseSchema,
  type CompileRequestJson,
  type CompileResponseJson,
  CompileResponseSchema,
  type ExportResponseJson,
  ExportResponseSchema,
  type GetRunRequestJson,
  type GetRunResponseJson,
  GetRunResponseSchema,
  type InitializeResponseJson,
  InitializeResponseSchema,
  type ListRunsRequestJson,
  type ListRunsResponseJson,
  ListRunsResponseSchema,
  type PlanRequestJson,
  type PlanResponseJson,
  PlanResponseSchema,
  type RunRequestJson,
  RunResponseSchema,
} from '../gen/vibranium/engine/v1/engine_pb.js';
import { type RunEventJson, RunEventSchema } from '../gen/vibranium/engine/v1/events_pb.js';
import { SidecarError, vcBinary } from './binary.js';
import {
  ConnectionError,
  EngineError,
  INVALID_PARAMS,
  JsonRpcClient,
  type RequestHandler,
  RpcError,
} from './client.js';

/** The engine.v1 contract version this SDK was generated from. */
export const CONTRACT_VERSION = '1.0.0';

export { SidecarError, vcBinary } from './binary.js';

/** The sidecar speaks a different major contract version. */
export class VersionMismatchError extends SidecarError {}

/** Checks a result against its message type; unknown fields from a newer `vc` are ignored. */
function checked<D extends DescMessage>(schema: D, value: unknown): MessageJsonType<D> {
  try {
    fromJson(schema, value as never, { ignoreUnknownFields: true });
  } catch (error) {
    throw new ConnectionError(
      `the sidecar sent a malformed ${schema.typeName}: ${(error as Error).message}`,
    );
  }
  return value as MessageJsonType<D>;
}

const major = (version: string): string => version.split('.')[0] ?? version;

const mismatch = (server: string): VersionMismatchError =>
  new VersionMismatchError(
    `vc speaks engine contract ${server || '(none)'}, this SDK speaks ${CONTRACT_VERSION}; ` +
      'install an SDK and a vc of the same major version',
  );

/** The contract version vc names when it refuses this SDK's at `initialize`, if that was why. */
function refusedContract(error: unknown): string | undefined {
  if (!(error instanceof RpcError) || error.code !== INVALID_PARAMS) return undefined;
  const data = error.data as { kind?: unknown; server?: unknown } | null | undefined;
  return data?.kind === 'contractVersion' && typeof data.server === 'string'
    ? data.server
    : undefined;
}

/** The streams an engine client talks over, and how to end them. */
export interface Channel {
  readonly input: NodeJS.ReadableStream & import('node:stream').Readable;
  readonly output: import('node:stream').Writable;
  /** Ends the channel; resolves once the other side has gone. */
  close(): Promise<void>;
}

/** Typed engine.v1 calls over JSON-RPC (`engine/<rpc>`), after `initialize`. */
export class EngineClient {
  readonly #rpc: JsonRpcClient;
  readonly #channel: Channel;

  private constructor(channel: Channel) {
    this.#channel = channel;
    this.#rpc = new JsonRpcClient(channel.input, channel.output);
  }

  /** Connects over `channel` and exchanges contract versions. */
  static async connect(channel: Channel): Promise<{ client: EngineClient; vcVersion: string }> {
    const client = new EngineClient(channel);
    const result = await client.#rpc
      .request('initialize', { contractVersion: CONTRACT_VERSION })
      .catch(async (error: unknown) => {
        const server = refusedContract(error);
        if (server === undefined) throw error;
        await client.close();
        throw mismatch(server);
      });
    const init: InitializeResponseJson = checked(InitializeResponseSchema, result);
    const theirs = init.contractVersion ?? '';
    if (major(theirs) !== major(CONTRACT_VERSION)) {
      await client.close();
      throw mismatch(theirs);
    }
    return { client, vcVersion: init.vcVersion ?? '' };
  }

  async compile(request: CompileRequestJson): Promise<CompileResponseJson> {
    return checked(CompileResponseSchema, await this.#rpc.request('engine/compile', request));
  }

  /**
   * Runs, sending each event to `onEvent` as it arrives; resolves after the last one. A
   * notification carries the stream's `RunResponse` whole under `event` (D1044); one with no
   * run event in it is skipped, as the server skips a message it cannot read. When an event
   * cannot be read or `onEvent` throws, the run is cancelled by its handle and fails with that
   * error once vc answers it, so its call slot and program stay held until the run has ended.
   * When `signal` aborts, a run still waiting for a call slot is never sent, and one already
   * sent is cancelled by its handle (D1069).
   */
  async run(
    request: RunRequestJson,
    onEvent: (event: RunEventJson) => void,
    signal?: AbortSignal,
  ): Promise<void> {
    let sent = false;
    const stop = (): void => {
      if (sent && request.handle) this.stop(request.handle);
    };
    signal?.addEventListener('abort', stop, { once: true });
    try {
      await this.#rpc.request(
        'engine/run',
        request,
        (params) => this.#event(params, onEvent, stop),
        {
          signal,
          onSent: () => (sent = true),
        },
      );
    } finally {
      signal?.removeEventListener('abort', stop);
    }
  }

  /** Hands a run notification's event to `onEvent`; a failure stops the run and is rethrown. */
  #event(params: unknown, onEvent: (event: RunEventJson) => void, stop: () => void): void {
    try {
      const message = (params as { event?: unknown }).event;
      if (message === undefined || message === null) return;
      const { event } = checked(RunResponseSchema, message);
      if (event) onEvent(checked(RunEventSchema, event));
    } catch (error) {
      stop();
      throw error;
    }
  }

  async plan(request: PlanRequestJson): Promise<PlanResponseJson> {
    return checked(PlanResponseSchema, await this.#rpc.request('engine/plan', request));
  }

  async export(program: string): Promise<ExportResponseJson> {
    return checked(ExportResponseSchema, await this.#rpc.request('engine/export', { program }));
  }

  /** Stops the run named `run` as one Ctrl-C does; sent even at the call limit. */
  async cancel(run: string): Promise<void> {
    await this.#rpc.request('engine/cancel', { run, level: 'CANCEL_LEVEL_STOP' });
  }

  /**
   * Cancels the run named `run` without waiting. A run vc no longer knows has ended already, as
   * has every run of a sidecar whose connection is gone (D1116); any other failure is a process
   * warning, as the run may still be going.
   */
  stop(run: string): void {
    this.cancel(run).catch((error: unknown) => {
      if (error instanceof EngineError && error.connectCode === 'not_found') return;
      if (error instanceof ConnectionError) return;
      const reason = error instanceof Error ? error.message : String(error);
      process.emitWarning(`vc could not cancel run ${run}: ${reason}`, {
        code: 'VIBRANIUM_CANCEL',
      });
    });
  }

  async release(program: string): Promise<void> {
    await this.#rpc.request('engine/release', { program });
  }

  async call(request: CallRequestJson): Promise<CallResponseJson> {
    return checked(CallResponseSchema, await this.#rpc.request('engine/call', request));
  }

  async listRuns(request: ListRunsRequestJson): Promise<ListRunsResponseJson> {
    return checked(ListRunsResponseSchema, await this.#rpc.request('engine/listRuns', request));
  }

  async getRun(request: GetRunRequestJson): Promise<GetRunResponseJson> {
    return checked(GetRunResponseSchema, await this.#rpc.request('engine/getRun', request));
  }

  /** Answers the sidecar's `method` requests, such as `callback.invoke`, with `handler`. */
  serve(method: string, handler: RequestHandler): void {
    this.#rpc.serve(method, handler);
  }

  /** Calls `listener` once, when the connection breaks or the session ends. */
  onBroken(listener: (error: Error) => void): void {
    this.#rpc.onFail(listener);
  }

  /** Ends the session: the sidecar exits once its input closes. */
  async close(): Promise<void> {
    this.#rpc.fail(new ConnectionError('the session is closed'));
    await this.#channel.close();
  }
}

/** How to start `vc sdk serve`. */
export interface SidecarOptions {
  /** The project root; the sidecar runs there. */
  readonly root: string;
  /** Default profiles, as `--profile`. */
  readonly profiles?: readonly string[];
  /** Default `--set key=value` overrides. */
  readonly sets?: readonly string[];
  /** The environment; `process.env` when left out. */
  readonly env?: NodeJS.ProcessEnv;
}

export function sidecarArgs(options: SidecarOptions): string[] {
  const args = ['sdk', 'serve'];
  if (options.profiles && options.profiles.length > 0)
    args.push('--profile', options.profiles.join(','));
  for (const set of options.sets ?? []) args.push('--set', set);
  return args;
}

const STDERR_TAIL = 4096;
const EXIT_GRACE_MS = 5000;
/** How long a sidecar that broke the connection has to exit before it counts as alive. */
const DEATH_GRACE_MS = 1000;

function waitClose(child: ChildProcess, ms: number): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null) return Promise.resolve();
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, ms);
    child.once('close', () => {
      clearTimeout(timer);
      resolve();
    });
  });
}

function childChannel(child: ChildProcess): Channel {
  return {
    input: child.stdout as NonNullable<ChildProcess['stdout']>,
    output: child.stdin as NonNullable<ChildProcess['stdin']>,
    close: async () => {
      child.stdin?.end();
      await waitClose(child, EXIT_GRACE_MS);
      if (child.exitCode === null && child.signalCode === null) child.kill();
    },
  };
}

/** Starts `vc sdk serve` in the project root and connects to it. */
export async function startSidecar(
  options: SidecarOptions,
): Promise<{ client: EngineClient; vcVersion: string; child: ChildProcess }> {
  const env = options.env ?? process.env;
  const bin = vcBinary(env);
  const child = spawn(bin, sidecarArgs(options), {
    cwd: options.root,
    env,
    stdio: ['pipe', 'pipe', 'pipe'],
    windowsHide: true,
  });
  let stderr = '';
  let spawnError: Error | undefined;
  child.stderr?.on('data', (chunk: Buffer) => {
    stderr = (stderr + chunk.toString('utf8')).slice(-STDERR_TAIL);
  });
  child.stderr?.on('error', () => undefined);
  child.on('error', (error) => {
    spawnError ??= error;
    child.stdout?.destroy();
  });
  const channel = childChannel(child);
  try {
    const { client, vcVersion } = await EngineClient.connect(channel);
    return { client, vcVersion, child };
  } catch (error) {
    if (!(error instanceof ConnectionError)) {
      await channel.close();
      throw error;
    }
    await waitClose(child, DEATH_GRACE_MS);
    if (spawnError) throw new SidecarError(`could not start ${bin}: ${spawnError.message}`);
    if (child.exitCode === null && child.signalCode === null) {
      await channel.close();
      throw new SidecarError(`${bin} sdk serve broke the protocol: ${error.message}`);
    }
    const how = child.signalCode ? `signal ${child.signalCode}` : `code ${child.exitCode}`;
    const tail = stderr.trim() ? `:\n${stderr.trim()}` : '';
    throw new SidecarError(`${bin} sdk serve exited with ${how}${tail}`);
  }
}
