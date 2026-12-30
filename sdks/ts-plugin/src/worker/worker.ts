import { type Answer, type Buffers } from './answer.js';
import { type RunChild, runDiagnose } from './child.js';

/** What a worker runs, and how often. */
export interface WorkerOptions {
  readonly node: string;
  /** The SDK's bin, found again before each check, so an upgraded SDK is picked up (D1869). */
  readonly script: () => string;
  readonly root: string;
  /** The pause after an edit before a check, in ms (D1872); 400 when left out. */
  readonly debounceMs?: number;
  /** How long a check may run before it is killed, in ms; 10 000 when left out. */
  readonly timeoutMs?: number;
  readonly run?: RunChild;
}

/** The buffers a check sends, read when it starts; `undefined` skips the check. */
export type Collect = () => Buffers | undefined;

/** Takes a check's answer with the buffers it sent. */
export type Land = (answer: Answer, buffers: Buffers) => void;

/**
 * Runs `vibranium-sdk diagnose` after each pause in edits (D1872): one child at a time, and while
 * one runs, at most one newer check waits; older waiting checks are dropped. The editor's texts
 * are read when a check starts, so the one that waits sends the latest.
 */
export class DiagnoseWorker {
  readonly #options: WorkerOptions;
  readonly #collect: Collect;
  readonly #land: Land;
  #timer: NodeJS.Timeout | undefined;
  #running: AbortController | undefined;
  #waiting = false;
  #disposed = false;

  constructor(options: WorkerOptions, collect: Collect, land: Land) {
    this.#options = options;
    this.#collect = collect;
    this.#land = land;
  }

  /** Asks for a check once edits pause. */
  request(): void {
    if (this.#disposed) return;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#start(), this.#options.debounceMs ?? 400);
    this.#timer.unref();
  }

  /** Stops: no more checks, and the running one is killed. */
  dispose(): void {
    this.#disposed = true;
    clearTimeout(this.#timer);
    this.#running?.abort();
  }

  #start(): void {
    if (this.#disposed) return;
    if (this.#running) {
      this.#waiting = true;
      return;
    }
    const buffers = this.#collect();
    if (buffers === undefined) return;
    const controller = new AbortController();
    this.#running = controller;
    void this.#check(buffers, controller.signal).finally(() => {
      this.#running = undefined;
      if (this.#waiting) {
        this.#waiting = false;
        this.#start();
      }
    });
  }

  async #check(buffers: Buffers, signal: AbortSignal): Promise<void> {
    const { node, root, timeoutMs = 10_000, run = runDiagnose } = this.#options;
    let answer: Answer;
    try {
      const script = this.#options.script();
      answer = await run({ node, script, root, buffers, timeoutMs, signal });
    } catch (error) {
      answer = { root, error: error instanceof Error ? error.message : String(error) };
    }
    if (!this.#disposed) this.#landSafely(answer, buffers);
  }

  /** Lands an answer; one that throws while it is shown lands as a failed check instead. */
  #landSafely(answer: Answer, buffers: Buffers): void {
    try {
      this.#land(answer, buffers);
    } catch (error) {
      const why = error instanceof Error ? error.message : String(error);
      try {
        this.#land(
          { root: this.#options.root, error: `the answer could not be shown: ${why}` },
          buffers,
        );
      } catch {
        // Nothing more can be shown; the next check starts afresh.
      }
    }
  }
}
