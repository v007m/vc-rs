import { createRequire } from 'node:module';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import type TS from 'typescript';
import {
  CodeActionKind,
  type Connection,
  DidChangeWatchedFilesNotification,
  ProposedFeatures,
  TextDocumentSyncKind,
  TextDocuments,
  createConnection,
} from 'vscode-languageserver/node';
import { TextDocument } from 'vscode-languageserver-textdocument';
import {
  type NodeHost,
  type RunChild,
  chooseNode,
  projectRoot,
} from '@v007m/vibranium-ts-plugin/worker';
import { Session, type SessionSetup, type Sink } from './session.js';

/** The file whose folder is a project root (D1869). */
const CONFIG = 'vibranium.config.yaml';

/** The LSP's `initializationOptions`, as the plugin's tsconfig entry (D1872, D1876, D1877). */
export interface LspOptions {
  readonly enabled?: boolean;
  readonly node?: string;
  readonly debounce?: number;
}

/** Where a project may keep TypeScript 5 or 6 beside a TypeScript 7: an npm alias. */
const ALIASES = ['typescript', 'typescript6', 'typescript5'];

/**
 * The `typescript` package the server parses with, 5 or 6 (a peer dependency; native TypeScript 7
 * has no JavaScript API, D1880): the project root's `typescript`, else an aliased copy there such
 * as `typescript6@npm:typescript@6`, else the one installed beside the server. A candidate of
 * another major is passed over.
 */
export function typescriptFor(root: string, beside: string = import.meta.url): typeof TS {
  const candidates = [
    ...ALIASES.map((name) => ({ from: join(root, 'package.json'), name })),
    { from: beside, name: 'typescript' },
  ];
  const passed: string[] = [];
  for (const { from, name } of candidates) {
    let ts: typeof TS;
    let version: unknown;
    try {
      ts = createRequire(from)(name) as typeof TS;
      version = (ts as { versionMajorMinor?: unknown } | undefined)?.versionMajorMinor;
    } catch {
      continue; // Not resolvable from there.
    }
    // TypeScript 7's package may have no JavaScript API at all, nor a version on it.
    const major = typeof version === 'string' ? Number(version.split('.')[0]) : undefined;
    if (major === 5 || major === 6) return ts;
    passed.push(`${name} ${typeof version === 'string' ? ts.version : 'with no JavaScript API'}`);
  }
  const why = passed.length > 0 ? ` (found ${passed.join(', ')})` : '';
  throw new Error(`no typescript 5 or 6 is installed${why}`);
}

/**
 * The session for the project root at or above `folder`, or why the server stays quiet there
 * (D1869). A missing SDK is no reason: each check finds it again, and says so until it is
 * installed. A relative `node` option is resolved by the caller, against the workspace folder.
 */
/** What tests swap when a session starts: what the Node choice sees, and the child run. */
export interface StartSeams {
  readonly host?: NodeHost;
  readonly run?: RunChild;
  /** A file's nearest project root, so a session takes only its own files under nested roots. */
  readonly rootOf?: (path: string) => string | undefined;
}

export function startSession(
  folder: string,
  options: LspOptions,
  sink: Sink,
  seams: StartSeams = {},
): Session | string {
  const { host, run, rootOf } = seams;
  if (options.enabled === false) return 'off in the initialization options';
  const root = projectRoot(folder);
  if (root === undefined) return 'no vibranium.config.yaml at or above the document: off';
  try {
    const ts = typescriptFor(root);
    const setup: SessionSetup = {
      root,
      node: chooseNode(
        options.node === undefined ? undefined : resolve(folder, options.node),
        host,
      ),
      ...(options.debounce === undefined ? {} : { debounce: options.debounce }),
      ...(run === undefined ? {} : { run }),
      ...(rootOf === undefined ? {} : { rootOf }),
    };
    return new Session(ts, setup, sink);
  } catch (error) {
    return `${error instanceof Error ? error.message : String(error)}: vc diagnostics are off`;
  }
}

/** An open document, as the server's document list holds it. */
export interface OpenDocument {
  readonly uri: string;
  getText(): string;
}

/** What a workspace starts sessions with, besides the options: the open documents too. */
export interface WorkspaceSeams extends StartSeams {
  readonly open?: () => Iterable<OpenDocument>;
}

/**
 * The sessions of a workspace, one per project root, found from each document's folder, as the
 * plugin shares one per root (D1880), so a project in a monorepo's subfolder is seen.
 */
export class Workspace {
  readonly #options: LspOptions;
  readonly #sink: Sink;
  readonly #seams: WorkspaceSeams;
  /** The session each open document went to last, so it drops the document when it moves. */
  readonly #homes = new Map<string, Session>();
  /** Each root's session, once one starts; a root that stays off is tried again. */
  readonly #sessions = new Map<string, Session>();
  /** Why each root stays off, so each reason is logged once. */
  readonly #off = new Map<string, string>();

  constructor(
    folder: string | undefined,
    options: LspOptions,
    sink: Sink,
    seams: WorkspaceSeams = {},
  ) {
    const node = options.node;
    const base = folder ?? process.cwd();
    this.#options = node === undefined ? options : { ...options, node: resolve(base, node) };
    this.#sink = sink;
    this.#seams = seams;
  }

  /**
   * The session for the document at `uri`, started with its root; none outside any project. Roots
   * are looked up each time, not remembered: after `vc init` (in a subfolder too) or `pnpm
   * install`, the next open or edit finds the right session, and the one before drops the file.
   */
  sessionFor(uri: string): Session | undefined {
    const session = this.#find(uri);
    this.#place(uri, session);
    return session;
  }

  /** A document closed: its session takes it down, and it has no home any more. */
  closed(uri: string): void {
    this.sessionFor(uri)?.closed(uri);
    this.#homes.delete(uri);
  }

  /** Puts a document in `session`; the session it was in before clears and drops what moved. */
  #place(uri: string, session: Session | undefined): void {
    const before = this.#homes.get(uri);
    if (before !== undefined && before !== session) before.regrouped();
    if (session === undefined) this.#homes.delete(uri);
    else this.#homes.set(uri, session);
  }

  #find(uri: string): Session | undefined {
    const root = this.#rootOf(uri);
    if (root === undefined) return undefined;
    const running = this.#sessions.get(root);
    if (running) return running;
    const rootOf = (path: string) => this.#rootOfPath(path);
    const started = startSession(root, this.#options, this.#sink, { ...this.#seams, rootOf });
    if (typeof started !== 'string') {
      this.#off.delete(root);
      this.#sessions.set(root, started);
      // A session that starts late takes every document already open whose nearest root it is.
      for (const doc of this.#seams.open?.() ?? []) {
        if (this.#rootOf(doc.uri) !== root) continue;
        this.#place(doc.uri, started);
        started.updated(doc.uri, doc.getText());
      }
      return started;
    }
    if (this.#off.get(root) !== started) this.#sink.log(`${root}: ${started}`);
    this.#off.set(root, started);
    return undefined;
  }

  /** The nearest project root of the file at `uri`: a nested project's own, not its parent's. */
  #rootOf(uri: string): string | undefined {
    return uri.startsWith('file:') ? this.#rootOfPath(fileURLToPath(uri)) : undefined;
  }

  /** Looked up each time (a few stat calls), so a config made or removed counts at once. */
  #rootOfPath(path: string): string | undefined {
    return projectRoot(dirname(path));
  }

  /**
   * A watched file changed: only its nearest root's running session hears of it. A project
   * config created or deleted moves roots, so each session drops the files that are no longer
   * its own, and their next open or edit finds the right one.
   */
  changed(uri: string): void {
    if (uri.startsWith('file:') && basename(fileURLToPath(uri)).toLowerCase() === CONFIG) {
      for (const session of this.all()) session.regrouped();
    }
    const root = this.#rootOf(uri);
    if (root !== undefined) this.#sessions.get(root)?.changed(uri);
  }

  /** Every session started so far. */
  all(): Session[] {
    return [...this.#sessions.values()];
  }

  dispose(): void {
    for (const session of this.all()) session.dispose();
  }
}

/** What the client watches for the server (D1872): files whose change can change a check. */
const WATCHED = [
  '**/*.{yaml,yml}',
  '**/.env.schema',
  '**/*.{ts,mts,cts,tsx,js,mjs,cjs,jsx}',
  '**/node_modules/@v007m/vibranium-sdk/package.json',
].map((globPattern) => ({ globPattern }));

/** Wires a workspace to a connection: documents in, diagnostics and quick fixes out. */
export function serve(connection: Connection = createConnection(ProposedFeatures.all)): void {
  const documents = new TextDocuments(TextDocument);
  let workspace: Workspace | undefined;
  const sink: Sink = {
    publish: (uri, diagnostics) => {
      connection
        .sendDiagnostics({ uri, diagnostics })
        .catch((error: unknown) => sink.log(`publishing diagnostics failed: ${String(error)}`));
    },
    log: (line) => connection.console.info(`[vibranium] ${line}`),
  };
  let watches = false;
  connection.onInitialize((params) => {
    watches = params.capabilities.workspace?.didChangeWatchedFiles?.dynamicRegistration === true;
    const uri = params.workspaceFolders?.[0]?.uri ?? params.rootUri;
    const folder = uri?.startsWith('file:') ? fileURLToPath(uri) : undefined;
    const options = (params.initializationOptions ?? {}) as LspOptions;
    if (options.enabled === false) sink.log('off in the initialization options');
    else workspace = new Workspace(folder, options, sink, { open: () => documents.all() });
    return {
      capabilities: {
        textDocumentSync: TextDocumentSyncKind.Incremental,
        codeActionProvider: { codeActionKinds: [CodeActionKind.QuickFix] },
      },
      serverInfo: { name: 'vibranium-ts-lsp' },
    };
  });
  connection.onInitialized(() => {
    if (!workspace || !watches) return;
    connection.client
      .register(DidChangeWatchedFilesNotification.type, { watchers: WATCHED })
      .catch((error: unknown) => sink.log(`the client refused file watches: ${String(error)}`));
  });
  connection.onDidChangeWatchedFiles(({ changes }) => {
    for (const change of changes) workspace?.changed(change.uri);
  });
  documents.onDidChangeContent(({ document }) =>
    workspace?.sessionFor(document.uri)?.updated(document.uri, document.getText()),
  );
  documents.onDidClose(({ document }) => workspace?.closed(document.uri));
  connection.onCodeAction(
    ({ textDocument, range }) =>
      workspace?.sessionFor(textDocument.uri)?.codeActions(textDocument.uri, range) ?? [],
  );
  connection.onShutdown(() => workspace?.dispose());
  documents.listen(connection);
  connection.listen();
}
