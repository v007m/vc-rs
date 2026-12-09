import { type RunEventJson, RunEventSchema } from '../gen/vibranium/engine/v1/events_pb.js';

type Payloads = Required<Omit<RunEventJson, 'seq'>>;

/** One run event, as `vc run --reporter json` streams them: its kind, sequence number and data. */
export type RunEvent = {
  [K in keyof Payloads]: { readonly type: K; readonly seq: number; readonly data: Payloads[K] };
}[keyof Payloads];

/** The event's kind and data; `undefined` for a kind this SDK does not know (a newer `vc`). */
const KINDS: ReadonlySet<string> = new Set(
  RunEventSchema.fields.filter((field) => field.oneof).map((field) => field.jsonName),
);

export function toRunEvent(json: RunEventJson): RunEvent | undefined {
  for (const [key, data] of Object.entries(json)) {
    if (!KINDS.has(key) || data === undefined) continue;
    return { type: key, seq: Number(json.seq ?? 0), data } as RunEvent;
  }
  return undefined;
}

/**
 * Events that arrive while one or more readers iterate them: each reader gets every event from the
 * start, then waits for more until the stream ends or fails.
 */
export class EventStream<T> implements AsyncIterable<T> {
  readonly #items: T[] = [];
  #wake: (() => void)[] = [];
  #done = false;
  #error: unknown;

  push(item: T): void {
    if (this.#done) return;
    this.#items.push(item);
    this.#notify();
  }

  end(error?: unknown): void {
    if (this.#done) return;
    this.#done = true;
    this.#error = error;
    this.#notify();
  }

  #notify(): void {
    const wake = this.#wake;
    this.#wake = [];
    for (const resolve of wake) resolve();
  }

  async *[Symbol.asyncIterator](): AsyncIterator<T> {
    let index = 0;
    for (;;) {
      while (index < this.#items.length) yield this.#items[index++] as T;
      if (this.#done) {
        if (this.#error !== undefined) throw this.#error;
        return;
      }
      await new Promise<void>((resolve) => this.#wake.push(resolve));
    }
  }
}
