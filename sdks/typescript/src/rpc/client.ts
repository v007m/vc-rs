import { type Readable, type Writable } from 'node:stream';
import { FrameDecoder, encodeFrame } from './framing.js';

/** A JSON-RPC error the sidecar answered with. */
export class RpcError extends Error {
  override readonly name: string = 'RpcError';

  constructor(
    readonly code: number,
    message: string,
    readonly data?: unknown,
  ) {
    super(message);
  }
}

/** An engine error (-32000), with the Connect code name (`not_found`, `invalid_argument`, …). */
export class EngineError extends RpcError {
  override readonly name = 'EngineError';

  constructor(
    message: string,
    readonly connectCode: string,
    data?: unknown,
  ) {
    super(ENGINE_ERROR, message, data);
  }
}

/** The connection to the sidecar is gone or broke the protocol. */
export class ConnectionError extends Error {
  override readonly name = 'ConnectionError';
}

export const ENGINE_ERROR = -32000;
export const METHOD_NOT_FOUND = -32601;
/** JSON-RPC's invalid-params code; vc answers a refused `initialize` with it. */
export const INVALID_PARAMS = -32602;

type Id = number;
interface Pending {
  resolve(value: unknown): void;
  reject(error: Error): void;
  onEvent?: ((params: unknown) => void) | undefined;
}

interface Message {
  jsonrpc?: string;
  id?: Id | string | null;
  method?: string;
  params?: unknown;
  result?: unknown;
  error?: { code: number; message: string; data?: unknown };
}

/** The notification a streamed `engine/run` sends for each event. */
export const RUN_EVENT = 'engine/runEvent';

function toError(error: NonNullable<Message['error']>): RpcError {
  const data = error.data as { code?: unknown } | undefined;
  if (error.code === ENGINE_ERROR && typeof data?.code === 'string') {
    return new EngineError(error.message, data.code, error.data);
  }
  return new RpcError(error.code, error.message, error.data);
}

/**
 * JSON-RPC 2.0 over a pair of streams with `Content-Length` framing. A request may take an event
 * handler: the `engine/runEvent` notifications that carry its id go to it, before its result.
 * A handler that throws fails only its request, whose later events and result are then ignored.
 */
export class JsonRpcClient {
  readonly #output: Writable;
  readonly #decoder = new FrameDecoder();
  readonly #pending = new Map<Id, Pending>();
  readonly #onFail: ((error: Error) => void)[] = [];
  #nextId = 1;
  #closed: Error | undefined;

  constructor(input: Readable, output: Writable) {
    this.#output = output;
    input.on('data', (chunk: Buffer) => this.#receive(chunk));
    input.on('end', () => this.fail(new ConnectionError('the sidecar closed its output')));
    input.on('close', () => this.fail(new ConnectionError('the sidecar closed its output')));
    input.on('error', (error: Error) => this.fail(new ConnectionError(error.message)));
    output.on('error', (error: Error) => this.fail(new ConnectionError(error.message)));
  }

  /** Sends a request; `onEvent` receives the run events streamed for it. */
  request<T>(method: string, params: unknown, onEvent?: (params: unknown) => void): Promise<T> {
    if (this.#closed) return Promise.reject(this.#closed);
    const id = this.#nextId++;
    return new Promise<T>((resolve, reject) => {
      this.#pending.set(id, { resolve: resolve as (value: unknown) => void, reject, onEvent });
      this.#send({ jsonrpc: '2.0', id, method, params });
    });
  }

  /** Whether the connection has failed or closed. */
  get closed(): boolean {
    return this.#closed !== undefined;
  }

  /** Calls `listener` once, when the connection fails or closes. */
  onFail(listener: (error: Error) => void): void {
    if (this.#closed) listener(this.#closed);
    else this.#onFail.push(listener);
  }

  /** Fails every request in flight, and every later one, with `error`. */
  fail(error: Error): void {
    if (this.#closed) return;
    this.#closed = error;
    for (const pending of this.#pending.values()) pending.reject(error);
    this.#pending.clear();
    for (const listener of this.#onFail.splice(0)) listener(error);
  }

  #send(message: Message): void {
    try {
      this.#output.write(encodeFrame(message));
    } catch (error) {
      this.fail(error instanceof Error ? error : new ConnectionError(String(error)));
    }
  }

  #receive(chunk: Buffer): void {
    if (this.#closed) return;
    let bodies: string[];
    try {
      bodies = this.#decoder.push(chunk);
    } catch (error) {
      this.fail(new ConnectionError(`the sidecar broke the framing: ${(error as Error).message}`));
      return;
    }
    for (const body of bodies) this.#dispatch(body);
  }

  #dispatch(body: string): void {
    let message: Message;
    try {
      message = JSON.parse(body) as Message;
    } catch {
      this.fail(
        new ConnectionError(`the sidecar sent a message that is not JSON: ${body.slice(0, 80)}`),
      );
      return;
    }
    if (message.method !== undefined) {
      this.#incoming(message);
      return;
    }
    if (message.id === null && message.error) {
      const { code, message: text } = message.error;
      this.fail(new ConnectionError(`the sidecar refused a message: ${text} (${code})`));
      return;
    }
    if (typeof message.id !== 'number') return;
    const pending = this.#pending.get(message.id);
    if (!pending) return;
    this.#pending.delete(message.id);
    if (message.error) pending.reject(toError(message.error));
    else pending.resolve(message.result ?? null);
  }

  #incoming(message: Message): void {
    if (message.method === RUN_EVENT) {
      const params = message.params as { id?: unknown } | undefined;
      const id = typeof params?.id === 'number' ? params.id : undefined;
      const target = id === undefined ? undefined : this.#pending.get(id);
      try {
        target?.onEvent?.(params);
      } catch (error) {
        if (id !== undefined) this.#pending.delete(id);
        target?.reject(error instanceof Error ? error : new ConnectionError(String(error)));
      }
      return;
    }
    if (message.id === undefined || message.id === null) return;
    const text =
      message.method === 'callback.invoke'
        ? 'inline callbacks run only in a test-runner session (D340), which this SDK does not have yet'
        : `the SDK has no method ${message.method}`;
    this.#send({
      jsonrpc: '2.0',
      id: message.id,
      error: { code: METHOD_NOT_FOUND, message: text },
    });
  }
}
