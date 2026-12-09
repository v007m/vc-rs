/**
 * Types for hook functions in `hooks/*.ts`, which run inside the engine (not in Node):
 * `import type { BeforeRequestHook } from '@v007m/vibranium-sdk'`. Types only; nothing here runs.
 */

/** A JSON value, as hooks receive and return them. */
export type Json = string | number | boolean | null | Json[] | { [key: string]: Json };

/** Headers by lower-case name; a repeated header's values are joined with `, `. */
export type Headers = Record<string, string>;

/** Timings of one exchange, in milliseconds; a phase that did not happen is 0. */
export interface Timing {
  readonly total: number;
  readonly dns: number;
  readonly connect: number;
  readonly tls: number;
  readonly firstByte: number;
  readonly download: number;
}

/** The request a `beforeRequest` hook receives and may return changed. */
export interface HookRequest {
  readonly method: string;
  readonly url: string;
  readonly path: string;
  readonly query: Record<string, string | string[]>;
  readonly headers: Headers;
  readonly body: Json;
}

/** The request as sent, as an `afterResponse` hook sees it. */
export interface SentRequest {
  readonly method: string;
  readonly url: string;
  readonly headers: Headers;
  readonly body: Json;
}

/** A response, as `afterResponse` hooks and custom checks see it. */
export interface HookResponse {
  readonly status: number;
  readonly headers: Headers;
  readonly body: Json;
  readonly timing: Timing;
}

/** Signs or changes a request before it is sent; returning `null` or `undefined` keeps it. */
export type BeforeRequestHook = (input: {
  readonly request: HookRequest;
}) => HookRequest | null | undefined;

/** Reads a request and its response; a throw fails the call, a return value is ignored. */
export type AfterResponseHook = (input: {
  readonly request: SentRequest;
  readonly response: HookResponse;
}) => void;

/** Run info a function action receives. */
export interface RunInfo {
  readonly profiles: readonly string[];
}

/** A `function:` action: each field of the object it returns is saved as a var. */
export type FunctionAction = (input: {
  readonly vars: Record<string, Json>;
  readonly run: RunInfo;
  /** The run's results, in `afterRun` only. */
  readonly results?: Json;
}) => Record<string, Json> | null | undefined;

/** A custom check: `true` passes; a text, or `{pass: false, message}`, fails with that message. */
export type CustomCheck = (input: {
  readonly response: HookResponse;
  readonly vars: Record<string, Json>;
}) => boolean | string | { readonly pass: boolean; readonly message?: string };
