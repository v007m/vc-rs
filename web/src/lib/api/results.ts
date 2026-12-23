import {
  CheckKind,
  ScoreVerdict,
  type Check,
  type Exchange,
  type Header,
  type Score,
} from '#lib/gen/vibranium/results/v1/results_pb.ts';
import { askedText } from '#lib/results/asked.ts';
import {
  modelOf,
  type CheckLine,
  type ExchangeLine,
  type LazyBody,
  type ScoreChip,
  type Verdict,
} from '#lib/results/types.ts';

/** What each kind of check is called when it names no header or body path. */
const kindLabel: Readonly<Record<CheckKind, string>> = {
  [CheckKind.UNSPECIFIED]: 'check',
  [CheckKind.STATUS]: 'status',
  [CheckKind.HEADER]: 'header',
  [CheckKind.SCHEMA]: 'schema',
  [CheckKind.MATCH]: 'match',
  [CheckKind.EQUALS]: 'equals',
  [CheckKind.SIZE]: 'size',
  [CheckKind.TIMING]: 'timing',
  [CheckKind.CEL]: 'expression',
  [CheckKind.CUSTOM]: 'custom',
  [CheckKind.ERRORS]: 'errors',
  [CheckKind.MESSAGES]: 'messages',
  [CheckKind.STATUS_MESSAGE]: 'status message',
  [CheckKind.TRAILER]: 'trailer',
  [CheckKind.ERROR]: 'error',
  [CheckKind.EXIT_CODE]: 'exit code',
  [CheckKind.STDOUT]: 'stdout',
  [CheckKind.STDERR]: 'stderr',
  [CheckKind.AI]: 'ai',
  [CheckKind.RATE]: 'rate',
  [CheckKind.SCORE]: 'scores',
};

/** Each wire verdict as the views write it; an unset one reads as an error. */
const verdictOf: Readonly<Record<ScoreVerdict, Verdict>> = {
  [ScoreVerdict.UNSPECIFIED]: 'error',
  [ScoreVerdict.PASS]: 'pass',
  [ScoreVerdict.FAIL]: 'fail',
  [ScoreVerdict.UNKNOWN]: 'unknown',
  [ScoreVerdict.ERROR]: 'error',
};

const decoder = new TextDecoder();

function pairs(headers: readonly Header[]): [string, string][] {
  return headers.map(({ name, value }) => [name, value]);
}

function body(bytes: Uint8Array): LazyBody | undefined {
  if (bytes.length === 0) return undefined;
  const text = decoder.decode(bytes);
  return () => Promise.resolve(text);
}

/** The engine's exchange as a view shows it; its values are already masked by the engine. */
export function exchangeLine(exchange: Exchange): ExchangeLine {
  const { timing } = exchange;
  return {
    method: exchange.method,
    url: exchange.url,
    status: exchange.status,
    ms: timing?.totalMs,
    timing: timing && {
      dnsMs: timing.dnsMs,
      connectMs: timing.connectMs,
      tlsMs: timing.tlsMs,
      firstByteMs: timing.firstByteMs,
      downloadMs: timing.downloadMs,
      totalMs: timing.totalMs,
    },
    requestHeaders: pairs(exchange.requestHeaders),
    responseHeaders: pairs(exchange.responseHeaders),
    requestBody: body(exchange.requestBody),
    responseBody: body(exchange.responseBody),
    truncated: exchange.bodyTruncated,
    asked: exchange.asked.length ? exchange.asked.map(askedText) : undefined,
  };
}

/** The engine's check as a view shows it: what it checked, and why it could not be evaluated. */
export function checkLine(check: Check): CheckLine {
  const { span } = check;
  return {
    label: check.target ?? kindLabel[check.kind] ?? 'check',
    passed: check.passed,
    expected: check.expected,
    actual: check.actual ?? check.error,
    location: span?.file ? `${span.file}:${span.startLine}` : undefined,
    score: check.score && scoreChip(check.score),
  };
}

/** The wire score as its chip shows it, with a model score's detail from its `raw`; a stored
 * score has no reason or detail (D1230). */
function scoreChip(score: Score): ScoreChip {
  return {
    value: score.value,
    verdict: verdictOf[score.verdict] ?? 'error',
    gates: score.gates,
    reason: score.reason || undefined,
    ...modelOf(score.raw),
  };
}
