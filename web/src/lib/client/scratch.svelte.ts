import type { Row } from './apiForm.ts';
import type { CallOutput } from './port.ts';
import {
  adhocWords,
  type AdhocPort,
  type AdhocRequest,
  type CallType,
  type Maybe,
  type Pair,
  type StreamPort,
} from './seams.ts';
import { varArg } from './response.ts';
import { sentBody, type ScratchBodyMode, type SentBody } from './scratchBody.ts';
import { StreamSession } from './stream.svelte.ts';
import { message, type VarRow } from './tab.svelte.ts';

export type ScratchList = 'headers' | 'query' | 'form';

function pairs(rows: readonly Row[]): Pair[] {
  return rows.filter((r) => r.on && r.name.trim()).map((r) => [r.name.trim(), r.value] as const);
}

/** `output` with its diagnostics naming "this request" in place of the stand-in file. */
function plain(output: CallOutput): CallOutput {
  const notices = output.notices.map(adhocWords);
  return { ...output, text: adhocWords(output.text), notices };
}

/**
 * A scratch tab (D539): a request with no api, sent against the project's profiles and auth.
 * An SSE or WebSocket request opens a stream in place of a send (D564).
 */
export class ScratchTab {
  readonly kind = 'scratch';
  readonly id: string;
  title = $state('Untitled request');
  type: CallType = $state('http');
  method = $state('GET');
  url = $state('');
  headers: Row[] = $state([]);
  query: Row[] = $state([]);
  body = $state('');
  bodyMode: ScratchBodyMode = $state('none');
  form: Row[] = $state([]);
  gqlQuery = $state('');
  gqlVariables = $state('');
  /** `''` inherits the profile's auth, `none` sends none, else an auth definition's ID (D1698). */
  auth = $state('');
  /** Call-level vars, sent like `--var`; never kept in storage. */
  vars: VarRow[] = $state([]);
  sending = $state(false);
  output: CallOutput | undefined = $state();
  /** Why the engine cannot send it yet, when it cannot. */
  unavailable: string | undefined = $state();
  error: string | undefined = $state();
  readonly stream: StreamSession;
  readonly #port: AdhocPort;

  constructor(port: AdhocPort & StreamPort, id: string) {
    this.#port = port;
    this.id = id;
    this.stream = new StreamSession(port);
  }

  /** What the method pill shows: the HTTP method, or `SSE` or `WS` for a stream. */
  /** A scratch request has no file to differ from, so closing it asks nothing (⇧⌥T opens it again). */
  readonly dirty = false;

  get badge(): string {
    if (this.type === 'http') return this.method;
    return this.type === 'sse' ? 'SSE' : 'WS';
  }

  /** What the body mode sends, or why it cannot (D1692). */
  get sent(): SentBody {
    if (this.type !== 'http') return {};
    const { bodyMode: mode, body: text, form, gqlQuery: query, gqlVariables: variables } = this;
    return sentBody({ mode, text, form, query, variables });
  }

  get bodyProblem(): string | undefined {
    return this.sent.problem;
  }

  get request(): AdhocRequest {
    const { body, contentType } = this.sent;
    const typed = this.headers.some((r) => r.on && r.name.trim().toLowerCase() === 'content-type');
    const extra: Pair[] = contentType && !typed ? [['content-type', contentType]] : [];
    const lists = { headers: [...pairs(this.headers), ...extra], query: pairs(this.query) };
    const vars = this.vars
      .filter((v) => v.name.trim() && v.value !== '')
      .map((v) => varArg(v.name.trim(), v.value));
    const sent = { type: this.type, method: this.method, url: this.url.trim(), ...lists, vars };
    const withAuth = this.auth === '' ? sent : { ...sent, auth: this.auth };
    return body === undefined ? withAuth : { ...withAuth, body };
  }

  addRow(list: ScratchList): void {
    this[list].push({ name: '', value: '', on: true });
  }

  removeRow(list: ScratchList, at: number): void {
    this[list].splice(at, 1);
  }

  addVar(): void {
    this.vars.push({ name: '', value: '' });
  }

  removeVar(at: number): void {
    this.vars.splice(at, 1);
  }

  /** GraphQL is an HTTP POST with a GraphQL body (D1696). */
  graphql(): void {
    [this.type, this.method, this.bodyMode] = ['http', 'POST', 'graphql'];
  }

  /** Sends an HTTP request; an SSE or WebSocket one opens its stream, which reads on its own. */
  /** The request as a curl command, as the engine would send it, with no credential in it. */
  async explain(): Promise<Maybe<string>> {
    return this.#port.explainAdhoc(this.request);
  }

  async send(): Promise<void> {
    if (this.sending || this.url.trim() === '') return;
    if (this.bodyProblem) {
      this.error = this.bodyProblem;
      return;
    }
    if (this.type !== 'http') {
      void this.stream.connect(this.request);
      return;
    }
    this.sending = true;
    try {
      const answer = await this.#port.callAdhoc(this.request);
      this.unavailable = answer.available ? undefined : answer.reason;
      this.output = answer.available ? plain(answer.value) : undefined;
      this.error = undefined;
    } catch (error) {
      this.error = adhocWords(message(error));
    } finally {
      this.sending = false;
    }
  }
}
