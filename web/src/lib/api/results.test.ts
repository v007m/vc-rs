import { create } from '@bufbuild/protobuf';
import { describe, expect, it } from 'vitest';
import {
  CheckKind,
  CheckSchema,
  ExchangeSchema,
  ScoreVerdict,
} from '#lib/gen/vibranium/results/v1/results_pb.ts';
import { checkLine, exchangeLine } from './results.ts';

const encoder = new TextEncoder();

describe('exchangeLine', () => {
  it('keeps the timing, the headers and the bodies, loaded when asked for', async () => {
    const line = exchangeLine(
      create(ExchangeSchema, {
        action: 'call users#createUser',
        method: 'POST',
        url: 'http://localhost:7421/users',
        status: 201,
        timing: { connectMs: 1.5, firstByteMs: 12, downloadMs: 0.5, totalMs: 14 },
        requestHeaders: [{ name: 'authorization', value: 'Bearer ••••' }],
        requestBody: encoder.encode('{"email":"grace@example.com"}'),
        bodyTruncated: true,
      }),
    );
    expect(line).toMatchObject({
      method: 'POST',
      status: 201,
      ms: 14,
      timing: { connectMs: 1.5, firstByteMs: 12, downloadMs: 0.5, totalMs: 14 },
      requestHeaders: [['authorization', 'Bearer ••••']],
      responseHeaders: [],
      responseBody: undefined,
      truncated: true,
    });
    expect(line.timing?.dnsMs).toBeUndefined();
    expect(await line.requestBody?.()).toBe('{"email":"grace@example.com"}');
  });

  it('words each paraphrase note the call got, and has none when it asked nothing', () => {
    const asked = [
      { pipe: 'paraphrase', api: 'rewriters#mini', variant: 2, cached: true, rewritesHash: 'abc' },
    ];
    const line = exchangeLine(create(ExchangeSchema, { method: 'GET', url: 'http://x/', asked }));
    expect(line.asked).toEqual(['paraphrase rewriters#mini · variant 2 · cached · rewrites abc']);
    expect(exchangeLine(create(ExchangeSchema, { method: 'GET' })).asked).toBeUndefined();
  });

  it('has no status or timing when no response came back', () => {
    const line = exchangeLine(create(ExchangeSchema, { method: 'GET', url: 'http://x/' }));
    expect([line.status, line.ms, line.timing]).toEqual([undefined, undefined, undefined]);
  });
});

describe('checkLine', () => {
  it('names a check by its target, or by its kind when it has none', () => {
    const status = checkLine(
      create(CheckSchema, {
        kind: CheckKind.STATUS,
        passed: false,
        expected: '201',
        actual: '500',
        span: { file: 'services/users/users.api.yaml', startLine: 14 },
      }),
    );
    expect(status).toEqual({
      label: 'status',
      passed: false,
      expected: '201',
      actual: '500',
      location: 'services/users/users.api.yaml:14',
    });
    const field = checkLine(
      create(CheckSchema, { kind: CheckKind.MATCH, target: 'body.email', passed: true }),
    );
    expect([field.label, field.location]).toEqual(['body.email', undefined]);
  });

  it('shows why a check could not be evaluated as what came back', () => {
    const line = checkLine(
      create(CheckSchema, { kind: CheckKind.CEL, expected: 'true', error: 'no field `id`' }),
    );
    expect([line.label, line.actual]).toEqual(['expression', 'no field `id`']);
  });

  it("keeps a score's value, verdict, gating and reason, and reads an unset verdict as an error", () => {
    const scored = (verdict: ScoreVerdict, reason: string) =>
      checkLine(
        create(CheckSchema, {
          kind: CheckKind.SCORE,
          target: 'citesPolicy',
          score: { scorer: 'match', value: 0.5, verdict, reason, threshold: 1, gates: true },
        }),
      ).score;
    expect(scored(ScoreVerdict.FAIL, 'the answer does not match "refund"')).toEqual({
      value: 0.5,
      verdict: 'fail',
      gates: true,
      reason: 'the answer does not match "refund"',
    });
    expect(scored(ScoreVerdict.UNSPECIFIED, '')).toEqual({
      value: 0.5,
      verdict: 'error',
      gates: true,
    });
    expect(checkLine(create(CheckSchema, { kind: CheckKind.STATUS })).score).toBeUndefined();
  });

  it("reads a model score's cache flag and detail from its raw, and nothing from another's", () => {
    const judged = (raw: string) =>
      checkLine(
        create(CheckSchema, {
          kind: CheckKind.SCORE,
          target: 'grounded',
          score: { scorer: 'judge', verdict: ScoreVerdict.UNKNOWN, gates: true, raw },
        }),
      ).score;
    const raw = JSON.stringify({
      judge: {
        api: 'judges#strict',
        model: 'gpt-4.1-mini',
        rubric: 'faithfulness',
        rubricHash: 'b3:9f2c41d0a7e3',
        cached: true,
        samples: [{ verdict: 'fail', score: 0, critique: 'Says 30 days.' }, 'odd'],
      },
    });
    expect(judged(raw)).toEqual({
      verdict: 'unknown',
      gates: true,
      cached: true,
      model: {
        api: 'judges#strict',
        model: 'gpt-4.1-mini',
        rubric: 'faithfulness',
        rubricHash: 'b3:9f2c41d0a7e3',
        samples: [{ verdict: 'fail', critique: 'Says 30 days.' }],
      },
    });
    const plugin = JSON.stringify({
      plugin: {
        id: 'toxicity',
        version: '0.1.0',
        categories: ['insult', 3],
        verdict: 'fail',
        cached: false,
      },
    });
    expect(judged(plugin)).toEqual({
      verdict: 'unknown',
      gates: true,
      cached: false,
      plugin: { id: 'toxicity', version: '0.1.0', categories: ['insult'], verdict: 'fail' },
    });
    expect(judged('{"matched": true}')).toEqual({ verdict: 'unknown', gates: true });
    expect(judged('not json')).toEqual({ verdict: 'unknown', gates: true });
  });
});
