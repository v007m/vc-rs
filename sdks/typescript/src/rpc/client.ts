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
/** The notification vc sends when it gives up on a request it sent (D1073); never answered. */
export const CANCEL_REQUEST = '$/cancelRequest';

/**
 * Answers a request the sidecar sends, such as `callback.invoke` (D1072). `signal` aborts when vc
 * cancels the request. A throw answers -32000 with the message and, under `data`, the stack.
 */
export type RequestHandler = (params: unknown, signal: AbortSignal) => Promise<unknown>;

type ServerId = string | number;

/** The error answer for what a handler threw (D1072). */
function handlerError(error: unknown): NonNullable<Message['error']> {
  const message = error instanceof Error ? error.message : String(error);
  const stack = error instanceof Error ? error.stack : undefined;
  return { code: ENGINE_ERROR, message, ...(stack === undefined ? {} : { data: { stack } }) };
}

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
  readonly #handlers = new Map<string, RequestHandler>();
  /** The sidecar's requests a handler is still answering, each with what aborts it. */
  readonly #serving = new Map<ServerId, AbortController>();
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

  /** Answers the sidecar's requests for `method` with `handler`; others get -32601. */
  serve(method: string, handler: RequestHandler): void {
    this.#handlers.set(method, handler);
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
    for (const serving of this.#serving.values()) serving.abort(error);
    this.#serving.clear();
    for (const listener of this.#onFail.splice(0)) listener(error);
  }

  #send(message: Message): void {
    let frame: Buffer;
    try {
      frame = encodeFrame(message);
    } catch (error) {
      this.fail(error instanceof Error ? error : new ConnectionError(String(error)));
      return;
    }
    this.#write(frame);
  }

  #write(frame: Buffer): void {
    try {
      this.#output.write(frame);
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
      process.emitWarning(`the sidecar refused a message: ${text} (${code})`, {
        code: 'VIBRANIUM_REFUSED',
      });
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
    if (message.method === CANCEL_REQUEST) {
      const id = (message.params as { id?: unknown } | undefined)?.id;
      if (typeof id === 'string' || typeof id === 'number') this.#serving.get(id)?.abort();
      return;
    }
    if (message.id === undefined || message.id === null) return;
    const handler = this.#handlers.get(message.method ?? '');
    if (handler) {
      void this.#answer(message.id, handler, message.params);
      return;
    }
    this.#send({
      jsonrpc: '2.0',
      id: message.id,
      error: { code: METHOD_NOT_FOUND, message: `the SDK has no method ${message.method}` },
    });
  }

  /**
   * Runs `handler` for the sidecar's request `id` and answers it, unless vc cancelled the request
   * meanwhile (it drops a late answer) or the connection is gone. An answer over the frame limit
   * or one that is not JSON is answered -32000 instead (D1074).
   */
  async #answer(id: ServerId, handler: RequestHandler, params: unknown): Promise<void> {
    const controller = new AbortController();
    this.#serving.set(id, controller);
    let reply: Message;
    try {
      reply = { jsonrpc: '2.0', id, result: (await handler(params, controller.signal)) ?? null };
    } catch (error) {
      reply = { jsonrpc: '2.0', id, error: handlerError(error) };
    } finally {
      if (this.#serving.get(id) === controller) this.#serving.delete(id);
    }
    if (controller.signal.aborted || this.#closed) return;
    let frame: Buffer;
    try {
      frame = encodeFrame(reply);
    } catch (error) {
      frame = encodeFrame({ jsonrpc: '2.0', id, error: handlerError(error) });
    }
    this.#write(frame);
  }
}
