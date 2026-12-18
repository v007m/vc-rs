import type { ConversedJson } from '../gen/vibranium/engine/v1/events_pb.js';
import type { TranscriptJson } from '../gen/vibranium/results/v1/results_pb.js';
import type { RunEvent } from './events.js';

/** The conversation a `conversed` event carries (D1368); `undefined` for any other event. */
export function conversedOf(event: RunEvent): ConversedJson | undefined {
  return event.type === 'conversed' ? event.data : undefined;
}

/** Which conversation: its action's label (`chat`, `call support#agent`) and, to tell test
 * instances apart, its owner's label (`support.talk#cancels [row 2]`). */
export interface ConversationAt {
  readonly action: string;
  readonly owner?: string;
}

/**
 * The transcript of the last conversation at `at`, so a retried call gives its last attempt's:
 * `transcriptOf(result.conversations, { action: 'chat' })?.stopped`.
 */
export function transcriptOf(
  conversations: readonly ConversedJson[],
  at: ConversationAt,
): TranscriptJson | undefined {
  const found = conversations.filter(
    (talk) =>
      talk.action?.label === at.action &&
      (at.owner === undefined || talk.owner?.label === at.owner),
  );
  return found.at(-1)?.transcript;
}

/** The tools a conversation called, by name, in the order it called them, every turn's. */
export function toolNames(transcript: TranscriptJson): string[] {
  return (transcript.turns ?? []).flatMap((turn) =>
    (turn.tools ?? []).map((tool) => tool.name ?? ''),
  );
}
