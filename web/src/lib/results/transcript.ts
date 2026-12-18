import type { Transcript as WireTranscript } from '#lib/gen/vibranium/results/v1/results_pb.ts';
import { pretty } from './types.ts';

/** One tool call of a model turn: its arguments and result as pretty JSON, or its error. */
export type ToolCall = Readonly<{
  name: string;
  args: string;
  result?: string;
  error?: string;
  /** The entry that answered it (`result`, `call`, …); absent for an unknown tool. */
  kind?: string;
}>;

/** One model turn, with what it cost. */
export type Turn = Readonly<{
  text: string;
  /** The finish reason of a turn that called no tool. */
  finish?: string;
  ms: number;
  /** `210/18 tok`, when the model told. */
  tokens?: string;
  cost?: number;
  tools: readonly ToolCall[];
  /** A simulated user's reply after the turn. */
  user?: string;
}>;

/** A looped call's conversation (D1368): masked by the run, its texts kept as bodies are. */
export type Conversation = Readonly<{
  /** The step: its `id`, else `call <api>`. */
  action: string;
  /** Why it stopped: `answered`, `until`, `max`, `error`, `user` or `turns`. */
  stopped: string;
  ms: number;
  opening?: string;
  turns: readonly Turn[];
  cost?: number;
}>;

type Json = Readonly<Record<string, unknown>>;

const isObject = (value: unknown): value is Json =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
const num = (value: unknown): number | undefined => (typeof value === 'number' ? value : undefined);
const text = (value: unknown): string | undefined =>
  typeof value === 'string' && value !== '' ? value : undefined;
const list = (value: unknown): readonly unknown[] => (Array.isArray(value) ? value : []);

/** `210/18 tok` from a usage object with both counts. */
function tokensOf(usage: unknown): string | undefined {
  if (!isObject(usage)) return undefined;
  const [input, output] = [num(usage['inputTokens']), num(usage['outputTokens'])];
  return input === undefined || output === undefined ? undefined : `${input}/${output} tok`;
}

/** A JSON text as it reads best: a string as it is, anything else pretty. */
function shown(json: string): string {
  try {
    const value: unknown = JSON.parse(json);
    return typeof value === 'string' ? value : JSON.stringify(value, null, 2);
  } catch {
    return pretty(json);
  }
}

const valueText = (value: unknown): string =>
  typeof value === 'string' ? value : JSON.stringify(value ?? null, null, 2);

function storedTool(tool: unknown): ToolCall {
  const raw = isObject(tool) ? tool : {};
  return {
    name: text(raw['name']) ?? '',
    args: valueText(raw['args']),
    result: raw['error'] == null ? valueText(raw['result']) : undefined,
    error: typeof raw['error'] === 'string' ? raw['error'] : undefined,
    kind: text(raw['kind']),
  };
}

function storedTurn(turn: unknown): Turn {
  const raw = isObject(turn) ? turn : {};
  const tools = list(raw['tools']).map(storedTool);
  return {
    text: text(raw['text']) ?? '',
    finish: tools.length ? undefined : text(raw['finishReason']),
    ms: num(raw['elapsedMs']) ?? 0,
    tokens: tokensOf(raw['usage']),
    cost: num(raw['cost']),
    tools,
    user: isObject(raw['user']) ? text(raw['user']['text']) : undefined,
  };
}

/** A conversation as the HTML report's data and the run snapshot keep it (camelCase JSON). */
export function storedConversation(action: string, transcript: unknown): Conversation {
  const raw = isObject(transcript) ? transcript : {};
  return {
    action,
    stopped: text(raw['stopped']) ?? '',
    ms: num(raw['elapsedMs']) ?? 0,
    opening: text(raw['opening']),
    turns: list(raw['turns']).map(storedTurn),
    cost: num(raw['cost']),
  };
}

const parsed = (json: string): unknown => {
  try {
    return JSON.parse(json);
  } catch {
    return undefined;
  }
};

/** A conversation off the wire, where usage, arguments and results are JSON texts. */
export function wireConversation(action: string, transcript: WireTranscript): Conversation {
  return {
    action,
    stopped: transcript.stopped,
    ms: Number(transcript.elapsedMs),
    opening: transcript.opening || undefined,
    turns: transcript.turns.map((turn) => ({
      text: turn.text,
      finish: turn.tools.length ? undefined : turn.finishReason || undefined,
      ms: Number(turn.elapsedMs),
      tokens: tokensOf(parsed(turn.usage)),
      cost: turn.cost,
      tools: turn.tools.map((tool) => ({
        name: tool.name,
        args: shown(tool.args),
        result: tool.error === undefined ? shown(tool.result) : undefined,
        error: tool.error,
        kind: tool.kind,
      })),
      user: turn.user?.text || undefined,
    })),
    cost: transcript.cost,
  };
}

/** `840ms`, `6.4s`, `2m 5s`, as the console words a duration. */
export function durationText(ms: number): string {
  if (ms < 1000) return `${Math.floor(ms)}ms`;
  if (ms < 60_000) return `${Math.floor(ms / 1000)}.${Math.floor((ms % 1000) / 100)}s`;
  return `${Math.floor(ms / 60_000)}m ${Math.floor((ms % 60_000) / 1000)}s`;
}

/** `$0.0213`; `<$0.0001` for a cost too small to show in four places. */
export function usdText(cost: number): string {
  return cost > 0 && cost < 0.00005 ? '<$0.0001' : `$${cost.toFixed(4)}`;
}

const plural = (count: number, word: string): string => `${count} ${word}${count === 1 ? '' : 's'}`;

/** `3 turns · 2 tool calls (lookupOrder, cancelOrder)`: the loop line before its stop word. */
export function turnsLine(conversation: Conversation): string {
  const tools = conversation.turns.flatMap((turn) => turn.tools.map((tool) => tool.name));
  const names = [...new Set(tools)];
  const named = names.length ? ` (${names.join(', ')})` : '';
  return `${plural(conversation.turns.length, 'turn')} · ${plural(tools.length, 'tool call')}${named}`;
}

/** The chips of a turn: its time, tokens, cost and finish reason. */
export function turnChips(turn: Turn): readonly string[] {
  return [
    durationText(turn.ms),
    turn.tokens,
    turn.cost === undefined ? undefined : usdText(turn.cost),
    turn.finish,
  ].filter((chip): chip is string => chip !== undefined);
}

/** How a stop reads: a natural end passes, `turns` warns, `max` and an error fail. */
export const stopClass: Readonly<Record<string, string>> = {
  answered: 'vc-pass',
  until: 'vc-pass',
  user: 'vc-pass',
  turns: 'vc-flaky',
  max: 'vc-fail',
  error: 'vc-fail',
};
