import { ConnectError } from '@connectrpc/connect';
import type { LoadPort, LoadRun, LoadUpdate } from './port.ts';

/**
 * The load run on screen: one started here and streaming, or one opened from the history. The
 * Runs space keeps one for the run started in it; each stored run's page has its own (D765).
 */
export class LoadSession {
  /** Replaced whole on every update. */
  run: LoadRun | undefined = $state.raw();
  /** Why there is no run: the engine has no load runs, or the stream broke off. */
  note: string | undefined = $state();
  /** The project's load scenarios, to start one; empty until listed. */
  scenarios: readonly string[] = $state([]);
  #abort: AbortController | undefined;
  /** The run `open` was last asked for, so a slower, older answer is dropped. */
  #wanted: number | undefined;
  readonly #port: LoadPort;

  constructor(port: LoadPort) {
    this.#port = port;
  }

  get running(): boolean {
    return this.run?.phase === 'running';
  }

  /** A session of its own on the same port, to show a stored run beside a streaming one. */
  viewer(): LoadSession {
    return new LoadSession(this.#port);
  }

  /** Shows stored run `id`, unless it is on screen already or a run is streaming. */
  async open(id: number): Promise<void> {
    if (this.running) return;
    this.#wanted = id;
    if (this.run?.id === id) {
      this.note = undefined;
      return;
    }
    await this.#guard(async () => {
      const stored = await this.#port.stored(id);
      // A run started meanwhile, or another run asked for since, stays on screen.
      if (this.running || this.#wanted !== id) return;
      if (stored.available) this.run = stored.value;
      else this.note = stored.reason;
    });
  }

  /** Lists the project's load scenarios. */
  async listScenarios(): Promise<void> {
    await this.#guard(async () => {
      const found = await this.#port.scenarios();
      if (found.available) this.scenarios = found.value;
      else this.note = found.reason;
    });
  }

  /** Starts `file` and resolves when its stream ends. */
  async start(file: string): Promise<void> {
    if (this.running) return;
    const abort = new AbortController();
    this.#abort = abort;
    await this.#guard(async () => {
      const started = await this.#port.start(file, abort.signal);
      if (!started.available) {
        this.note = started.reason;
        return;
      }
      this.run = started.value.run;
      for await (const update of started.value.updates) this.run = step(this.run, update);
    });
    if (this.running && this.run) this.run = { ...this.run, phase: 'stopped' };
  }

  /** Puts away an ended run, so the scenarios show to start another. */
  clear(): void {
    if (this.running) return;
    this.run = undefined;
    this.note = undefined;
  }

  /** Stops the running load run by closing its stream, which the engine takes as one Ctrl-C. */
  stop(): void {
    this.#abort?.abort();
  }

  async #guard(work: () => Promise<void>): Promise<void> {
    this.note = undefined;
    try {
      await work();
    } catch (error) {
      if (!this.#abort?.signal.aborted) this.note = ConnectError.from(error).rawMessage;
    }
  }
}

/** `run` after one more update. */
export function step(run: LoadRun, update: LoadUpdate): LoadRun {
  if ('tick' in update) return { ...run, ticks: [...run.ticks, update.tick] };
  return { ...run, id: update.id, phase: update.finished, report: update.report };
}
