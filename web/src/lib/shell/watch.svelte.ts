import { Code, ConnectError, type Client } from '@connectrpc/connect';
import { createContext } from 'svelte';
import type { EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';

/** The part of the engine the file watch reads, so tests can pass a fake. */
export type WatchClient = Pick<Client<typeof EngineService>, 'watchFiles'>;

/** Whether the page is shown, and how to hear when that changes, so tests can pass a fake. */
export interface Visibility {
  visible(): boolean;
  /** Calls `listener` on each change; the returned function stops it. */
  onChange(listener: () => void): () => void;
}

/** The document's own visibility (the Page Visibility API). */
export const pageVisibility: Visibility = {
  visible: () => document.visibilityState !== 'hidden',
  onChange(listener) {
    document.addEventListener('visibilitychange', listener);
    return () => document.removeEventListener('visibilitychange', listener);
  },
};

/** Why the watch is not following the stream, if it is not. */
export type WatchStatus = 'watching' | 'hidden' | 'full';

/**
 * The project's files as they change on disk (D1601): `WatchFiles` streams each batch of saved
 * definition files, `changed` holds the last batch and `revision` is bumped for each, so the
 * screens that show the files read them again. A stream that ends or fails (no project yet, the
 * server restarting) is opened again after `retryMs`, until the watch is stopped.
 *
 * The stream is open only while the page is shown (D1818): a hidden tab closes it, so tabs left
 * open do not use up the browser's connections or the server's watchers, and on its return the
 * tab opens it again and bumps `revision` with `missed` set, as anything may have changed. A
 * server that refuses one more watcher is not asked again until the page is next shown.
 */
export class FileWatch {
  /** Bumped for each batch of changed files, and when the page is shown again. */
  revision = $state(0);
  /** The paths, relative to the project root, of the last batch. */
  changed: readonly string[] = $state.raw([]);
  /** Whether the last bump was the page coming back, when any file may have changed. */
  missed = $state(false);
  /** Whether the stream is followed, or why not. */
  status: WatchStatus = $state('hidden');
  readonly #client: WatchClient;
  readonly #retryMs: number;
  readonly #visibility: Visibility;

  constructor(client: WatchClient, retryMs = 5000, visibility: Visibility = pageVisibility) {
    this.#client = client;
    this.#retryMs = retryMs;
    this.#visibility = visibility;
  }

  /** Follows the stream while the page is shown, until the returned function is called. */
  start(): () => void {
    let stream: AbortController | undefined;
    let shown = false;
    const sync = (): void => {
      const visible = this.#visibility.visible();
      if (visible && !stream) {
        stream = new AbortController();
        if (shown) this.#missed();
        void this.#follow(stream.signal);
      } else if (!visible && stream) {
        stream.abort();
        stream = undefined;
        this.status = 'hidden';
      }
      shown ||= visible;
    };
    const stopListening = this.#visibility.onChange(sync);
    sync();
    return () => {
      stopListening();
      stream?.abort();
    };
  }

  #missed(): void {
    this.changed = [];
    this.missed = true;
    this.revision += 1;
  }

  async #follow(signal: AbortSignal): Promise<void> {
    while (!signal.aborted) {
      this.status = 'watching';
      try {
        for await (const { paths } of this.#client.watchFiles({}, { signal })) {
          this.changed = paths;
          this.missed = false;
          this.revision += 1;
        }
      } catch (error) {
        if (ConnectError.from(error).code === Code.ResourceExhausted) {
          this.status = 'full';
          return;
        }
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
