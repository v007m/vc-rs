import { type Readable, type Writable } from 'node:stream';
import { FrameDecoder, encodeFrame } from './framing.js';
import { Slots } from './slots.js';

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
/** vc's answer to a request past `MOST_CALLS`. */
export const BUSY = -32001;
/** The most requests `vc sdk serve` runs at once; past them it answers busy, but `ALWAYS_THROUGH`. */
export const MOST_CALLS = 64;
const ALWAYS_THROUGH = new Set(['engine/cancel', 'engine/release']);
/** How often a busy answer is retried, after 25, 50, 100 and 200 ms. */
const BUSY_RETRIES = 4;
const BUSY_BACKOFF_MS = 25;

type Id = number;

/** How a request waits for its call slot. */
export interface Queue {
  /** Takes a request still waiting out of the queue, unsent, when it aborts. */
  readonly signal?: AbortSignal | undefined;
  /** Told each time the request goes out. */
  readonly onSent?: () => void;
}
interface Pending {
  resolve(value: unknown): void;
  reject(error: Error): void;
  onEvent?: ((params: unknown) => void) | undefined;
  /** What its event handler threw; the request fails with it once its answer comes. */
  failed?: Error;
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
 * At most `MOST_CALLS` requests are in flight; the rest wait, and a busy answer is retried.
 */
export class JsonRpcClient {
  readonly #output: Writable;
  readonly #calls = new Slots(MOST_CALLS);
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

  /**
   * Sends a request; `onEvent` receives the run events streamed for it. While it waits for a
   * call slot, `queue.signal` aborting takes it out of the queue unsent (D1069); `onSent` is
   * told each time it goes out.
   */
  async request<T>(
    method: string,
    params: unknown,
    onEvent?: (params: unknown) => void,
    queue: Queue = {},
  ): Promise<T> {
    const send = async (): Promise<T> => {
      queue.signal?.throwIfAborted();
      queue.onSent?.();
      return this.#request<T>(method, params, onEvent);
    };
    for (let attempt = 0; ; attempt += 1) {
      try {
        return await (ALWAYS_THROUGH.has(method) ? send() : this.#calls.hold(send, queue.signal));
      } catch (error) {
        if (!(error instanceof RpcError) || error.code !== BUSY || attempt >= BUSY_RETRIES) {
          throw error;
        }
        await new Promise((resolve) => setTimeout(resolve, BUSY_BACKOFF_MS * 2 ** attempt));
      }
    }
  }

  #request<T>(method: string, params: unknown, onEvent?: (params: unknown) => void): Promise<T> {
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
    for (const pending of this.#pending.values()) pending.reject(pending.failed ?? error);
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
    if (pending.failed) pending.reject(pending.failed);
    else if (message.error) pending.reject(toError(message.error));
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
        if (target) {
          target.failed = error instanceof Error ? error : new ConnectionError(String(error));
          target.onEvent = undefined;
        }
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
