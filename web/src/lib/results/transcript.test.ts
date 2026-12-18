import { create } from '@bufbuild/protobuf';
import { describe, expect, it } from 'vitest';
import { TranscriptSchema } from '#lib/gen/vibranium/results/v1/results_pb.ts';
import {
  durationText,
  storedConversation,
  turnChips,
  turnsLine,
  usdText,
  wireConversation,
} from './transcript.ts';

const wire = create(TranscriptSchema, {
  stopped: 'answered',
  elapsedMs: 2100n,
  opening: 'where is 4411',
  usage: '{}',
  turns: [
    {
      text: '',
      finishReason: 'tool_calls',
      elapsedMs: 640n,
      usage: '{"inputTokens":210,"outputTokens":18}',
      cost: 0.0004,
      tools: [
        { name: 'lookup', args: '{"orderId":"4411"}', result: '"shipped"', kind: 'result' },
        {
          name: 'sendEmail',
          args: '{}',
          result: '{"error":"unknown tool"}',
          error: 'unknown tool sendEmail',
        },
      ],
    },
    { text: 'It shipped.', finishReason: 'stop', elapsedMs: 300n, usage: '{}' },
  ],
});

describe('transcript', () => {
  it('reads the wire, where usage, arguments and results are JSON texts', () => {
    const talk = wireConversation('chat', wire);
    expect(turnsLine(talk)).toBe('2 turns · 2 tool calls (lookup, sendEmail)');
    expect([talk.stopped, talk.ms, talk.opening]).toEqual(['answered', 2100, 'where is 4411']);
    const [first, last] = talk.turns;
    if (!first || !last) throw new Error('two turns');
    expect(turnChips(first)).toEqual(['640ms', '210/18 tok', '$0.0004']);
    expect(turnChips(last)).toEqual(['300ms', 'stop']);
    expect(first.tools[0]).toEqual({
      name: 'lookup',
      args: '{\n  "orderId": "4411"\n}',
      result: 'shipped',
      error: undefined,
      kind: 'result',
    });
    expect(first.tools[1]).toMatchObject({
      result: undefined,
      error: 'unknown tool sendEmail',
      kind: undefined,
    });
  });

  it('reads the stored JSON the same way, and a transcript without its texts', () => {
    const stored = storedConversation('chat', {
      stopped: 'max',
      elapsedMs: 900,
      opening: null,
      turns: [
        {
          text: '',
          elapsedMs: 900,
          usage: {},
          cost: null,
          tools: [{ name: 'lookup', args: null, result: null, error: '' }],
        },
      ],
      cost: null,
    });
    expect(stored).toMatchObject({ stopped: 'max', opening: undefined, cost: undefined });
    expect(stored.turns[0]?.tools[0]).toMatchObject({ args: 'null', result: undefined, error: '' });
    expect(storedConversation('x', 'not an object')).toMatchObject({ stopped: '', turns: [] });
  });

  it('words times and costs as the console does', () => {
    expect([durationText(840), durationText(6_450), durationText(125_000)]).toEqual([
      '840ms',
      '6.4s',
      '2m 5s',
    ]);
    expect([usdText(0.0213), usdText(0.00001), usdText(0)]).toEqual([
      '$0.0213',
      '<$0.0001',
      '$0.0000',
    ]);
  });
});
