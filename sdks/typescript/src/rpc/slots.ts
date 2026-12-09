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

  /** Runs `use` once a slot is free, and frees it when `use` settles. */
  async hold<T>(use: () => Promise<T>): Promise<T> {
    if (this.#held >= this.#size) {
      await new Promise<void>((resolve) => this.#waiting.push(resolve));
    } else {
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
}
