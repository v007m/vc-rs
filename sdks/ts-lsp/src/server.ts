import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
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
import { type NodeHost, chooseNode, projectRoot } from '@v007m/vibranium-ts-plugin/worker';
import { Session, type SessionSetup, type Sink } from './session.js';

/** The LSP's `initializationOptions`, as the plugin's tsconfig entry (D1872, D1876, D1877). */
export interface LspOptions {
  readonly enabled?: boolean;
  readonly node?: string;
  readonly debounce?: number;
}

/**
 * The `typescript` package the server parses with (a peer dependency, 5 or 6): the project
 * root's, else the one installed beside the server; native TypeScript 7 has no JavaScript API
 * (D1880).
 */
export function typescriptFor(root: string, beside: string = import.meta.url): typeof TS {
  const load = (from: string) => createRequire(from)('typescript') as typeof TS;
  let ts: typeof TS | undefined;
  for (const from of [join(root, 'package.json'), beside]) {
    try {
      ts = load(from);
      break;
    } catch {
      // Not resolvable from there.
    }
  }
  if (!ts) throw new Error('the typescript package (5 or 6) is not installed');
  const major = Number(ts.versionMajorMinor.split('.')[0]);
  if (major < 5 || major > 6) throw new Error(`typescript ${ts.version} is not 5 or 6`);
  return ts;
}

/**
 * The session for a workspace folder, or why the server stays quiet (D1869). A missing SDK is no
 * reason: each check finds it again, and says so until it is installed.
 */
export function startSession(
  folder: string,
  options: LspOptions,
  sink: Sink,
  host?: NodeHost,
): Session | string {
  if (options.enabled === false) return 'off in the initialization options';
  const root = projectRoot(folder);
  if (root === undefined) return 'no vibranium.config.yaml at or above the workspace: off';
  try {
    const ts = typescriptFor(root);
    const setup: SessionSetup = {
      root,
      // A relative `node` is the workspace folder's, as the plugin's is the tsconfig's.
      node: chooseNode(
        options.node === undefined ? undefined : resolve(folder, options.node),
        host,
      ),
      ...(options.debounce === undefined ? {} : { debounce: options.debounce }),
    };
    return new Session(ts, setup, sink);
  } catch (error) {
    return `${error instanceof Error ? error.message : String(error)}: vc diagnostics are off`;
  }
}

/** What the client watches for the server (D1872): files whose change can change a check. */
const WATCHED = [
  '**/*.{yaml,yml}',
  '**/.env.schema',
  '**/*.{ts,mts,cts,tsx,js,mjs,cjs,jsx}',
  '**/node_modules/@v007m/vibranium-sdk/package.json',
].map((globPattern) => ({ globPattern }));

/** Wires a session to a connection: documents in, diagnostics and quick fixes out. */
export function serve(connection: Connection = createConnection(ProposedFeatures.all)): void {
  const documents = new TextDocuments(TextDocument);
  let session: Session | undefined;
  const sink: Sink = {
    publish: (uri, diagnostics) => void connection.sendDiagnostics({ uri, diagnostics }),
    log: (line) => connection.console.info(`[vibranium] ${line}`),
  };
  let watches = false;
  connection.onInitialize((params) => {
    watches = params.capabilities.workspace?.didChangeWatchedFiles?.dynamicRegistration === true;
    const uri = params.workspaceFolders?.[0]?.uri ?? params.rootUri;
    const folder = uri?.startsWith('file:') ? fileURLToPath(uri) : undefined;
    const options = (params.initializationOptions ?? {}) as LspOptions;
    const started = folder ? startSession(folder, options, sink) : 'no workspace folder: off';
    if (typeof started === 'string') connection.console.info(`[vibranium] ${started}`);
    else session = started;
    return {
      capabilities: {
        textDocumentSync: TextDocumentSyncKind.Incremental,
        codeActionProvider: { codeActionKinds: [CodeActionKind.QuickFix] },
      },
      serverInfo: { name: 'vibranium-ts-lsp' },
    };
  });
  connection.onInitialized(() => {
    if (session && watches)
      void connection.client.register(DidChangeWatchedFilesNotification.type, {
        watchers: WATCHED,
      });
  });
  connection.onDidChangeWatchedFiles(({ changes }) => {
    for (const change of changes) session?.changed(change.uri);
  });
  documents.onDidChangeContent(({ document }) =>
    session?.updated(document.uri, document.getText()),
  );
  documents.onDidClose(({ document }) => session?.closed(document.uri));
  connection.onCodeAction(
    ({ textDocument, range }) => session?.codeActions(textDocument.uri, range) ?? [],
  );
  connection.onShutdown(() => session?.dispose());
  documents.listen(connection);
  connection.listen();
}
