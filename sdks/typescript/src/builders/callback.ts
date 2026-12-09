import {
  type AfterResponseHook,
  type BeforeRequestHook,
  type CustomCheck,
  type FunctionAction,
} from '../hooks.js';
import { BUILD, type BuildContext, type CallbackNamer, type Plain } from './node.js';
import { type CallSite, captureSite } from './site.js';

/** What an inline callback gets beside its input. */
export interface CallbackContext {
  /** Aborts when vc gives up on the callback: its wait ran out (V5116) or the run was cancelled. */
  readonly signal: AbortSignal;
}

type Awaitable<T> = T | Promise<T>;
type HookFunction = (input: never) => unknown;

/**
 * A function the test runner runs in Node when the engine reaches it (tier 3, D340): it takes the
 * input the tier-2 hook `H` takes, and may return its value or a promise of it.
 */
export type Inline<H extends HookFunction> = (
  input: Parameters<H>[0],
  context: CallbackContext,
) => Awaitable<ReturnType<H>>;

/** An inline `function:` action. */
export type InlineFunction = Inline<FunctionAction>;
/** An inline custom check. */
export type InlineCheck = Inline<CustomCheck>;
/** An inline `beforeRequest` hook. */
export type InlineBeforeRequest = Inline<BeforeRequestHook>;
/** An inline `afterResponse` hook. */
export type InlineAfterResponse = Inline<AfterResponseHook>;

// eslint-disable-next-line @typescript-eslint/no-explicit-any -- each place types its own input
type AnyInline = (input: any, context: CallbackContext) => unknown;

/** An inline function where a hook reference goes; it is written as `callback:<id>` (D1070). */
export class Callback {
  /** @internal */
  constructor(
    readonly fn: AnyInline,
    readonly site: CallSite,
  ) {}

  [BUILD](ctx: BuildContext): Plain {
    ctx.record(this.site);
    return `callback:${ctx.callbacks.name(this.fn, this.site)}`;
  }
}

/** A hook reference as written, or an inline function made into a `Callback`. */
export function hookRef(ref: string | AnyInline): string | Callback {
  return typeof ref === 'function' ? new Callback(ref, captureSite()) : ref;
}

/** One registered callback. */
export interface CallbackEntry {
  readonly id: string;
  readonly fn: AnyInline;
  /** Where the builder call that took the function is. */
  readonly site: CallSite;
}

/** Told when a callback throws or returns what is not JSON, with the error and the callback. */
export type CallbackErrorListener = (error: unknown, callback: CallbackEntry) => void;

/**
 * The inline functions of one project, each under an ID (`cb1`, `cb2`, …) that stays the same
 * for the same function, and the `callback.invoke` handler that runs them (D1072).
 */
export class CallbackRegistry implements CallbackNamer {
  readonly #ids = new Map<AnyInline, string>();
  readonly #entries = new Map<string, CallbackEntry>();
  readonly #onError: CallbackErrorListener | undefined;

  constructor(onError?: CallbackErrorListener) {
    this.#onError = onError;
  }

  name(fn: AnyInline, site: CallSite): string {
    const known = this.#ids.get(fn);
    if (known !== undefined) return known;
    const id = `cb${this.#entries.size + 1}`;
    this.#ids.set(fn, id);
    this.#entries.set(id, { id, fn, site });
    return id;
  }

  /** The callback registered under `id`. */
  get(id: string): CallbackEntry | undefined {
    return this.#entries.get(id);
  }

  get size(): number {
    return this.#entries.size;
  }

  /** Runs the callback `params.id` names with `params.input`, as `callback.invoke` asks. */
  async invoke(params: unknown, signal: AbortSignal): Promise<unknown> {
    const { id, input } = (params ?? {}) as { id?: unknown; input?: unknown };
    const entry = typeof id === 'string' ? this.#entries.get(id) : undefined;
    if (!entry) throw new Error(`this project has no inline callback ${String(id)}`);
    try {
      const value = await entry.fn(input, { signal });
      checkJson(value);
      return value ?? null;
    } catch (error) {
      this.#onError?.(error, entry);
      throw error;
    }
  }
}

/** Throws unless `value` turns into JSON as it is, with nothing dropped or changed. */
export function checkJson(value: unknown): void {
  JSON.stringify(value, (key, item: unknown) => {
    const kind = typeof item;
    if (kind === 'function' || kind === 'symbol' || kind === 'bigint') {
      throw new TypeError(
        `a callback returned a ${kind}${key ? ` at ${key}` : ''}, which is not JSON`,
      );
    }
    if (kind === 'number' && !Number.isFinite(item)) {
      throw new TypeError(
        `a callback returned ${String(item)}${key ? ` at ${key}` : ''}, which is not JSON`,
      );
    }
    return item;
  });
}
