import { resolve } from 'node:path';
import { BUILD_ROOT } from '../builders/paths.js';
import { type CallSite, formatSite } from '../builders/site.js';
import {
  type CheckJson,
  type ExchangeJson,
  type SpanJson,
  type TestJson,
} from '../gen/vibranium/results/v1/results_pb.js';

/** Where a span of the engine's lies: the builder call for a code test, else the file itself. */
export type SiteOf = (file: string, line: number, column: number) => CallSite | undefined;

const KIND = /^CHECK_KIND_/;

function place(span: SpanJson | undefined, root: string, siteOf: SiteOf): string | undefined {
  if (!span?.file) return undefined;
  const line = span.startLine ?? 1;
  const column = span.startColumn ?? 1;
  const site = span.file.startsWith(BUILD_ROOT) ? siteOf(span.file, line, column) : undefined;
  return formatSite(site ?? { file: resolve(root, span.file), line, column }, root);
}

function checkLines(check: CheckJson, root: string, siteOf: SiteOf): string[] {
  const kind = (check.kind ?? 'check').replace(KIND, '').toLowerCase();
  const what = check.target ? `${kind} ${check.target}` : kind;
  const got = check.error ?? `expected ${check.expected ?? '?'}, got ${check.actual ?? 'nothing'}`;
  const lines = [`  ✕ ${what}: ${got}${check.code ? ` [${check.code}]` : ''}`];
  if (check.diff) lines.push(...check.diff.split('\n').map((line) => `      ${line}`));
  const at = place(check.span, root, siteOf);
  if (at) lines.push(`    --> ${at}`);
  return lines;
}

const body = (base64: string | undefined): string | undefined =>
  base64 ? Buffer.from(base64, 'base64').toString('utf8') : undefined;

function exchangeLines(exchange: ExchangeJson): string[] {
  const status = exchange.status === undefined ? 'no response' : String(exchange.status);
  const lines = [`  ${exchange.method ?? ''} ${exchange.url ?? ''} → ${status}`];
  for (const header of exchange.requestHeaders ?? [])
    lines.push(`    > ${header.name}: ${header.value}`);
  const request = body(exchange.requestBody);
  if (request) lines.push(`    > ${request}`);
  for (const header of exchange.responseHeaders ?? [])
    lines.push(`    < ${header.name}: ${header.value}`);
  const response = body(exchange.responseBody);
  if (response) lines.push(`    < ${response}${exchange.bodyTruncated ? ' …' : ''}`);
  return lines;
}

/** Why `test` failed or was blocked: the failure, each failed check, and the redacted exchanges. */
export function failureText(test: TestJson, root: string, siteOf: SiteOf): string {
  const failure = test.failure;
  const headline = test.blockedBy
    ? `blocked by ${test.blockedBy}`
    : `${failure?.message ?? 'failed'}${failure?.code ? ` [${failure.code}]` : ''}`;
  const lines = [
    `${test.label ?? test.id ?? 'test'}: ${headline}${failure?.action ? ` (in ${failure.action})` : ''}`,
  ];
  for (const check of test.checks ?? [])
    if (check.passed !== true) lines.push(...checkLines(check, root, siteOf));
  const exchanges = test.exchanges ?? [];
  if (exchanges.length > 0) lines.push('', 'exchanges (redacted):');
  for (const exchange of exchanges) lines.push(...exchangeLines(exchange));
  return lines.join('\n');
}

const parsed = (text: string | undefined): unknown => {
  if (text === undefined) return undefined;
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return text;
  }
};

/**
 * A vc test that failed or was blocked, as the test runner's assertion error: the message holds
 * the whole story; `expected` and `actual` are the first failed check's, so the runner shows a diff.
 */
export class TestFailure extends Error {
  readonly expected: unknown;
  readonly actual: unknown;
  readonly showDiff: boolean;

  constructor(test: TestJson, message: string) {
    super(message);
    this.name = 'AssertionError';
    const check = (test.checks ?? []).find((item) => item.passed !== true && !item.error);
    this.expected = parsed(check?.expected);
    this.actual = parsed(check?.actual);
    this.showDiff = check?.expected !== undefined && check.actual !== undefined;
    this.stack = `${this.name}: ${message}`;
  }
}
