import { resolve } from 'node:path';
import {
  type CallbackEntry,
  type CallbackErrorListener,
  CallbackRegistry,
} from '../builders/callback.js';
import { type BuiltFile, type FileBuilder } from '../builders/files.js';
import { fileId, overlayPath, projectPath, siteSource } from '../builders/paths.js';
import {
  type CallResponseJson,
  type GetRunResponseJson,
  type ListRunsRequestJson,
  type ListRunsResponseJson,
  type RunRequestJson,
  type RunnerOnlyJson,
} from '../gen/vibranium/engine/v1/engine_pb.js';
import { type ConversedJson } from '../gen/vibranium/engine/v1/events_pb.js';
import { type SummaryJson } from '../gen/vibranium/results/v1/results_pb.js';
import { type EngineClient, startSidecar } from '../rpc/sidecar.js';
import { emitYaml } from '../yaml/emit.js';
import { SourceMap } from '../yaml/sourcemap.js';
import { CompileError, type Diagnostic, mapDiagnostic } from './diagnostics.js';
import { OptionError } from './errors.js';
import { EventStream, type RunEvent, toRunEvent } from './events.js';
import { summaryOf } from './summaries.js';
import { conversedOf } from './conversations.js';
import { abortable } from './abort.js';
import { parseResponse } from './responses.js';
import { MOST_PINNED, Slots } from '../rpc/slots.js';
import { type PlanResult, type SelectOptions, plannedInstance, selection } from './plan.js';
import { type CallSite } from '../builders/site.js';

/** The request vc sends to run an inline function (D1072). */
const CALLBACK_INVOKE = 'callback.invoke';

/** A `--set` value. */
export type SetValue = string | number | boolean;

export interface ProjectOptions {
  /** The project root, where `vibranium.config.yaml` is. */
  readonly root: string;
  /** Default profiles for every run and call, as `--profile`. */
  readonly profile?: string | readonly string[];
  /** Default `--set` overrides for every run and call. */
  readonly sets?: Readonly<Record<string, SetValue>>;
  /** The environment the sidecar runs in; `process.env` when left out. */
  readonly env?: NodeJS.ProcessEnv;
  /**
   * Told when an inline function throws or returns what is not JSON. vc reports the message
   * (V5103 in a check, V5115 elsewhere) but not the stack, which this receives (D1072).
   */
  readonly onCallbackError?: CallbackErrorListener;
}

/** Profiles and overrides for one run or call, on top of the project's. */
export interface Overrides {
  readonly profile?: string | readonly string[];
  readonly sets?: Readonly<Record<string, SetValue>>;
}

export interface RunOptions extends Overrides, SelectOptions {
  readonly repeat?: number;
  /** Replays a run with its seed. */
  readonly seed?: string | number | bigint;
  readonly bail?: boolean;
  readonly concurrency?: number;
  /**
   * Only the tests that failed in the last run of the files on disk. Not once `add()` has added
   * files, whose program that run may not match: that is an `OptionError`, so rerun failures with
   * `select`, or from a project with no code files.
   */
  readonly failed?: boolean;
  readonly noCache?: boolean;
  /** `false` makes a check run: no history entry, report files or alerts (D670). Kept by default. */
  readonly record?: boolean;
  readonly strict?: boolean;
  /** Report formats to write, such as `junit`. */
  readonly reports?: readonly string[];
  readonly out?: string;
  /**
   * Cancels the run when it aborts: `engine/cancel` stops it as one Ctrl-C does, and the run
   * rejects with the signal's reason (an `AbortError` unless `abort()` was given one). A signal
   * already aborted rejects before anything is compiled.
   */
  readonly signal?: AbortSignal;
}

export type RunStatus = 'passed' | 'failed' | 'cancelled' | 'unknown';

export interface Totals {
  readonly passed: number;
  readonly failed: number;
  readonly blocked: number;
  readonly flaky: number;
  readonly skipped: number;
  readonly allowedFailures: number;
  /** Summaries whose gates failed; each fails the run (D1319). */
  readonly summariesFailed: number;
}

export interface RunResult {
  readonly status: RunStatus;
  readonly ok: boolean;
  readonly totals: Totals;
  /** Each summarised test's summary, in the order the run reduced them (D1323). */
  readonly summaries: readonly SummaryJson[];
  /** Each looped call's conversation, in the order their actions ended (D1368): read one with
   * `transcriptOf`. Its texts are there only under `history.bodies: all` (D1382). */
  readonly conversations: readonly ConversedJson[];
  /**
   * What the compile found. A compile that gives no program throws a `CompileError` instead; one
   * that gives a program runs, as `vc run` does, with any errors only checks find (D1064).
   */
  readonly diagnostics: readonly Diagnostic[];
}

/** What `plan()` takes: a selection, profiles and overrides, and a repeat count. */
export interface PlanOptions extends Overrides, SelectOptions {
  readonly repeat?: number;
}

/** A test, or a whole file, the export left out because only this process can run it (D1075). */
export interface RunnerOnly {
  /** The overlay path of the file it is in. */
  readonly path: string;
  /** The test's full ID; empty when the whole file was left out. */
  readonly test: string;
  /** The inline functions that keep it here, with the builder call that took each. */
  readonly callbacks: readonly CallbackEntry[];
}

/** `export()`'s files, and what the compile found, as `RunResult.diagnostics` holds it. */
export interface ExportResult {
  /** The files the builders add, as the engine writes them in the house style, by path. */
  readonly files: Readonly<Record<string, string>>;
  readonly diagnostics: readonly Diagnostic[];
  /** What the files leave out: tests and files with an inline function (D340, D1075). */
  readonly runnerOnly: readonly RunnerOnly[];
}

/** What `add()` made of a builder's file. */
export interface AddedFile {
  /** The source path it came from, relative to the root. */
  readonly from: string;
  /** Its file ID. */
  readonly id: string;
  /** The YAML the SDK wrote. */
  readonly text: string;
  /** The tree, with the call site of each node. */
  readonly built: BuiltFile;
}

/** A run in progress: await it for the result, or iterate `events()` as they arrive. */
export type RunHandle = Promise<RunResult> & {
  /** The run's events, from the first; each call gives a reader of its own. */
  events(): AsyncIterable<RunEvent>;
};

export interface CallOptions extends Overrides {
  /** Keep what the call creates instead of running its cleanup. */
  readonly keep?: boolean;
}

export interface SavedValue {
  readonly name: string;
  readonly from: string;
  readonly value: string;
}

export interface CallResult {
  /** `vc call`'s exit code: 0 when every check passed. */
  readonly exit: number;
  readonly ok: boolean;
  /** As `vc call` prints it. */
  readonly text: string;
  /** The response's status code, when a response came. */
  readonly status?: number;
  /** The response body, when it was JSON. */
  readonly body?: unknown;
  readonly saved: readonly SavedValue[];
  readonly notices: readonly string[];
  readonly checks: NonNullable<CallResponseJson['checks']>;
  readonly exchange?: CallResponseJson['exchange'];
}

interface Emitted extends AddedFile {
  readonly map: SourceMap;
}

interface Program {
  readonly handle: string | undefined;
  readonly diagnostics: readonly Diagnostic[];
}

const STATUS: Record<string, RunStatus> = {
  RUN_STATUS_PASSED: 'passed',
  RUN_STATUS_FAILED: 'failed',
  RUN_STATUS_CANCELLED: 'cancelled',
};

const list = (value: string | readonly string[] | undefined): string[] =>
  value === undefined ? [] : typeof value === 'string' ? [value] : [...value];

const sets = (values: Readonly<Record<string, SetValue>> | undefined): string[] =>
  Object.entries(values ?? {}).map(([key, value]) => `${key}=${String(value)}`);

function totals(json: Partial<Record<keyof Totals, number>> | undefined): Totals {
  return {
    passed: json?.passed ?? 0,
    failed: json?.failed ?? 0,
    blocked: json?.blocked ?? 0,
    flaky: json?.flaky ?? 0,
    skipped: json?.skipped ?? 0,
    allowedFailures: json?.allowedFailures ?? 0,
    summariesFailed: json?.summariesFailed ?? 0,
  };
}

/**
 * A project the engine compiles and runs: the YAML files on disk, plus the files builders add,
 * which the engine reads as unsaved files under `.vibranium/build/ts/` (D335). The sidecar starts
 * on the first engine call, is replaced once its connection breaks (D1058), and stops on `close()`.
 */
export class Project implements AsyncDisposable {
  readonly root: string;
  readonly #options: ProjectOptions;
  readonly #files = new Map<string, Emitted>();
  readonly #callbacks: CallbackRegistry;
  readonly #pins = new Slots(MOST_PINNED);
  #client: Promise<EngineClient> | undefined;
  readonly #retiring = new Set<Promise<void>>();
  #vcVersion: string | undefined;
  #runs = 0;

  constructor(options: ProjectOptions) {
    this.root = resolve(options.root);
    this.#options = options;
    this.#callbacks = new CallbackRegistry(options.onCallbackError);
  }

  /**
   * Adds a builder's file. Its path mirrors the module that called `testFile()` or `apiFile()`,
   * or `source` (a path inside the project) when given. Inline functions in it run in this
   * process when the engine reaches them (D340); such a file compiles only here, not on disk.
   */
  add(file: FileBuilder, source?: string): this {
    const from = projectPath(this.root, source ?? siteSource(file.site));
    const path = overlayPath(from, file.kind);
    const taken = this.#files.get(path);
    if (taken) {
      throw new Error(
        `two ${file.kind} files map to ${path}: ${taken.from} and ${from}; give one a source path with add(file, source)`,
      );
    }
    const built = file.build(this.#callbacks);
    const text = emitYaml(built.tree);
    this.#files.set(path, {
      from,
      id: fileId(path, file.kind),
      text,
      built,
      map: new SourceMap(text, built.sites),
    });
    return this;
  }

  /** What `add()` made of each file, by the path the engine reads it at. */
  added(): ReadonlyMap<string, AddedFile> {
    return this.#files;
  }

  /** The YAML text of each file the builders add, by the path the engine reads it at. */
  files(): ReadonlyMap<string, string> {
    return new Map([...this.#files].map(([path, file]) => [path, file.text]));
  }

  /** The `vc` version the sidecar reported, once it has started. */
  get vcVersion(): string | undefined {
    return this.#vcVersion;
  }

  /**
   * Compiles the project as `vc check` does and returns every diagnostic, mapped to the builder
   * calls. With no files added, the compile pins nothing, so there is nothing to release.
   */
  async check(): Promise<readonly Diagnostic[]> {
    if (this.#files.size > 0)
      return this.#withProgram(false, async (program) => program.diagnostics);
    const response = await (await this.#engine()).compile({ overlay: {}, pin: false });
    return (response.diagnostics ?? []).map((json) => mapDiagnostic(json, new Map()));
  }

  /** The files the builders add, as the engine writes them in the house style. */
  async export(): Promise<ExportResult> {
    return this.#withProgram(true, async ({ handle, diagnostics }, engine) => {
      const response = handle ? await engine.export(handle) : {};
      const cut = (response.runnerOnly ?? []).map((entry: RunnerOnlyJson): RunnerOnly => ({
        path: entry.path ?? '',
        test: entry.test ?? '',
        callbacks: (entry.callbacks ?? []).flatMap((id) => this.#callbacks.get(id) ?? []),
      }));
      return { files: response.files ?? {}, diagnostics, runnerOnly: cut };
    });
  }

  /**
   * The test instances a run with `options` would run, in run order, as `vc plan` lists them
   * (D1076): one per example row and repeat. Nothing runs and no secret is loaded.
   */
  async plan(options: PlanOptions = {}): Promise<PlanResult> {
    const request = (program: string | undefined) => ({
      selection: selection(options),
      ...this.#overrides(options),
      ...(options.repeat === undefined ? {} : { repeat: options.repeat }),
      ...(program ? { program } : {}),
    });
    const planned = async ({ handle, diagnostics }: Program, engine: EngineClient) => {
      const response = await engine.plan(request(handle));
      return {
        line: response.line ?? '',
        instances: (response.planned ?? []).map(plannedInstance),
        notices: response.notices ?? [],
        diagnostics,
      };
    };
    if (this.#files.size > 0) return this.#withProgram(true, planned);
    return planned({ handle: undefined, diagnostics: [] }, await this.#engine());
  }

  /**
   * The builder call behind a place in a file `add()` added, given as the engine gives places:
   * its project path and 1-based line and column; `undefined` for any other file.
   */
  siteOf(path: string, line: number, column: number): CallSite | undefined {
    return this.#files.get(path)?.map.siteAt(line, column);
  }

  /** Runs tests; with no selection, every test in the project. */
  run(options: RunOptions = {}): RunHandle {
    const events = new EventStream<RunEvent>();
    const result = this.#run(options, events);
    result.then(
      () => events.end(),
      (error: unknown) => events.end(error),
    );
    result.catch(() => undefined);
    return Object.assign(result, { events: () => events });
  }

  /** Calls one api from the files on disk, as `vc call` does. */
  async call(
    api: string,
    vars: Readonly<Record<string, SetValue>> = {},
    options: CallOptions = {},
  ): Promise<CallResult> {
    const engine = await this.#engine();
    const response = await engine.call({
      api,
      vars: sets(vars),
      keep: options.keep ?? false,
      ...this.#overrides(options),
    });
    const exit = response.exit ?? 0;
    return {
      exit,
      ok: exit === 0,
      text: response.text ?? '',
      ...parseResponse(response.responseJson),
      saved: (response.saved ?? []).map((s) => ({
        name: s.name ?? '',
        from: s.from ?? '',
        value: s.value ?? '',
      })),
      notices: response.notices ?? [],
      checks: response.checks ?? [],
      exchange: response.exchange,
    };
  }

  /** Recorded runs, newest first. */
  async listRuns(filter: ListRunsRequestJson = {}): Promise<ListRunsResponseJson> {
    return (await this.#engine()).listRuns(filter);
  }

  /** One recorded run with its tests; the latest when `id` is left out. */
  async getRun(id?: number | bigint | string): Promise<GetRunResponseJson> {
    return (await this.#engine()).getRun(id === undefined ? {} : { id: String(id) });
  }

  /** Stops the sidecar. */
  async close(): Promise<void> {
    const client = this.#client;
    this.#client = undefined;
    if (client) await (await client.catch(() => undefined))?.close();
    await Promise.all(this.#retiring);
  }

  async [Symbol.asyncDispose](): Promise<void> {
    await this.close();
  }

  #engine(): Promise<EngineClient> {
    if (this.#client) return this.#client;
    const started: Promise<EngineClient> = startSidecar({
      root: this.root,
      profiles: list(this.#options.profile),
      sets: sets(this.#options.sets),
      ...(this.#options.env ? { env: this.#options.env } : {}),
    }).then(({ client, vcVersion }) => {
      this.#vcVersion = vcVersion;
      client.serve(CALLBACK_INVOKE, (params, signal) => this.#callbacks.invoke(params, signal));
      client.onBroken(() => this.#retire(started, client));
      return client;
    });
    this.#client = started;
    started.catch(() => {
      if (this.#client === started) this.#client = undefined;
    });
    return started;
  }

  #retire(started: Promise<EngineClient>, client: EngineClient): void {
    if (this.#client !== started) return;
    this.#client = undefined;
    const closing = client.close().catch(() => undefined);
    this.#retiring.add(closing);
    void closing.then(() => this.#retiring.delete(closing));
  }

  #overrides(options: Overrides): { profiles?: string[]; sets?: string[] } {
    return {
      ...(options.profile === undefined ? {} : { profiles: list(options.profile) }),
      ...(options.sets === undefined ? {} : { sets: sets(options.sets) }),
    };
  }

  /**
   * Compiles the builders' files to a program pinned for `use` alone, so operations at once never
   * evict each other's program (D1046), and releases it however `use` ends. A session pins at most
   * `MOST_PINNED` programs; past that, operations wait for one to end. With `needed`, a compile
   * that gives no program throws a `CompileError`; errors with a program go on, as in `vc run`.
   * A failed release retires the connection, so the pins it held go with it.
   */
  async #withProgram<T>(
    needed: boolean,
    use: (program: Program, engine: EngineClient) => Promise<T>,
  ): Promise<T> {
    return this.#pins.hold(async () => {
      const started = this.#engine();
      const engine = await started;
      const overlay = Object.fromEntries([...this.#files].map(([path, file]) => [path, file.text]));
      const response = await engine.compile({ overlay, pin: true });
      const handle = response.program || undefined;
      try {
        const maps = new Map([...this.#files].map(([path, file]) => [path, file.map]));
        const diagnostics = (response.diagnostics ?? []).map((json) => mapDiagnostic(json, maps));
        if (needed && !handle) throw new CompileError(diagnostics);
        return await use({ handle, diagnostics }, engine);
      } finally {
        if (handle) await engine.release(handle).catch(() => this.#retire(started, engine));
      }
    });
  }

  async #run(options: RunOptions, events: EventStream<RunEvent>): Promise<RunResult> {
    const { signal } = options;
    signal?.throwIfAborted();
    if (options.failed && this.#files.size > 0) throw failedWithFiles();
    const run = `sdk-${++this.#runs}`;
    const execute = async (program: Program, engine: EngineClient): Promise<RunResult> => {
      signal?.throwIfAborted();
      let finished: RunEvent | undefined;
      const summaries: SummaryJson[] = [];
      const conversations: ConversedJson[] = [];
      const request = this.#runRequest(options, program.handle, run);
      await engine.run(
        request,
        (json) => {
          const event = toRunEvent(json);
          if (!event) return;
          if (event.type === 'runFinished') finished = event;
          const summary = summaryOf(event);
          if (summary) summaries.push(summary);
          const conversed = conversedOf(event);
          if (conversed) conversations.push(conversed);
          events.push(event);
        },
        signal,
      );
      const data = finished?.type === 'runFinished' ? finished.data : undefined;
      const status = STATUS[data?.status ?? ''] ?? 'unknown';
      return {
        status,
        ok: status === 'passed',
        totals: totals(data?.totals),
        summaries,
        conversations,
        diagnostics: program.diagnostics,
      };
    };
    const work =
      this.#files.size > 0
        ? this.#withProgram(true, execute)
        : this.#engine().then((engine) => execute({ handle: undefined, diagnostics: [] }, engine));
    return signal ? abortable(work, signal) : work;
  }

  /** The request for a run named `run`, the handle `engine/cancel` stops it by (D1065). */
  #runRequest(options: RunOptions, program: string | undefined, run: string): RunRequestJson {
    return {
      handle: run,
      selection: selection(options),
      ...this.#overrides(options),
      ...(options.repeat === undefined ? {} : { repeat: options.repeat }),
      ...(options.seed === undefined ? {} : { seed: String(options.seed) }),
      bail: options.bail ?? false,
      ...(options.concurrency === undefined ? {} : { concurrency: options.concurrency }),
      failed: options.failed ?? false,
      noCache: options.noCache ?? false,
      ...(options.record === undefined ? {} : { record: options.record }),
      strict: options.strict ?? false,
      reports: [...(options.reports ?? [])],
      ...(options.out === undefined ? {} : { out: options.out }),
      ...(program ? { program } : {}),
    };
  }
}

/** Why `failed` and builder files don't mix: the server refuses `failed` with a program (D1046). */
const failedWithFiles = (): OptionError =>
  new OptionError(
    'failed',
    "it reruns the tests that failed in the last run of the files on disk, which the builders' " +
      'files may not match, so it cannot be used once add() has added files: rerun failures with ' +
      '`select` (their test IDs), or from a project with no code files',
  );

/** A project at `root`; builders' files join it with `add()`. */
export function project(options: ProjectOptions): Project {
  return new Project(options);
}
