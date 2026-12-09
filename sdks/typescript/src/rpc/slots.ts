/** How many programs one `vc sdk serve` session keeps pinned at once (D1046). */
export const MOST_PINNED = 64;

/** A counting semaphore: at most `size` holders at once, the rest wait in turn. */
export class Slots {
  readonly #size: number;
  readonly #waiting: (() => void)[] = [];
  #held = 0;

  constructor(size: number) {
    this.#size = size;
  }

  /**
   * Runs `use` once a slot is free, and frees it when `use` settles. If `signal` aborts while it
   * waits, it leaves the queue and rejects with the signal's reason, and `use` never runs.
   */
  async hold<T>(use: () => Promise<T>, signal?: AbortSignal): Promise<T> {
    signal?.throwIfAborted();
    if (this.#held >= this.#size) await this.#wait(signal);
    else {
      this.#held += 1;
    }
    try {
      return await use();
    } finally {
      const next = this.#waiting.shift();
      if (next) next();
      else this.#held -= 1;
    }
  }

  #wait(signal: AbortSignal | undefined): Promise<void> {
    return new Promise<void>((resolve, reject) => {
      const abort = (): void => {
        this.#waiting.splice(this.#waiting.indexOf(wake), 1);
        reject(signal?.reason as unknown);
      };
      const wake = (): void => {
        signal?.removeEventListener('abort', abort);
        resolve();
      };
      this.#waiting.push(wake);
      signal?.addEventListener('abort', abort, { once: true });
    });
  }
}
