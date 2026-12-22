import type { Client } from '@connectrpc/connect';
import { createContext } from 'svelte';
import type { EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';

/** The part of the engine the file watch reads, so tests can pass a fake. */
export type WatchClient = Pick<Client<typeof EngineService>, 'watchFiles'>;

/**
 * The project's files as they change on disk (D1601): `WatchFiles` streams each batch of saved
 * definition files, `changed` holds the last batch and `revision` is bumped for each, so the
 * screens that show the files read them again. A stream that ends or fails (no project yet, the
 * server restarting) is opened again after `retryMs`, until the watch is stopped.
 */
export class FileWatch {
  /** Bumped for each batch of changed files. */
  revision = $state(0);
  /** The paths, relative to the project root, of the last batch. */
  changed: readonly string[] = $state.raw([]);
  readonly #client: WatchClient;
  readonly #retryMs: number;

  constructor(client: WatchClient, retryMs = 5000) {
    this.#client = client;
    this.#retryMs = retryMs;
  }

  /** Follows the stream until the returned function is called. */
  start(): () => void {
    const stop = new AbortController();
    void this.#follow(stop.signal);
    return () => stop.abort();
  }

  async #follow(signal: AbortSignal): Promise<void> {
    while (!signal.aborted) {
      try {
        for await (const { paths } of this.#client.watchFiles({}, { signal })) {
          this.changed = paths;
          this.revision += 1;
        }
      } catch {
        // Opened again below, unless stopped.
      }
      await pause(this.#retryMs, signal);
    }
  }
}

/** Resolves after `ms`, or at once when `signal` aborts. */
function pause(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((done) => {
    const timer = setTimeout(done, ms);
    signal.addEventListener(
      'abort',
      () => {
        clearTimeout(timer);
        done();
      },
      { once: true },
    );
  });
}

/** The app's file watch: the root layout starts it, and the screens that show files read it. */
export const [getFileWatch, setFileWatch] = createContext<FileWatch>();
