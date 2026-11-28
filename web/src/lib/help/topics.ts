import { agentsTopics, settingsTopics } from './adminTopics.ts';
import { clientTopics } from './clientTopics.ts';
import { runsTopics } from './runsTopics.ts';
import { keyTopics, shellTopics } from './shellTopics.ts';
import { testsTopics } from './testsTopics.ts';

import type { HelpEntry, HelpGroup } from './entry.ts';

export type { HelpEntry, HelpGroup } from './entry.ts';

/** Every part of the app in the order the Help page shows them: the shell, the five spaces, keys. */
export const helpGroups: readonly HelpGroup[] = [
  shellTopics,
  clientTopics,
  testsTopics,
  runsTopics,
  agentsTopics,
  settingsTopics,
  keyTopics,
];

function matches(item: HelpEntry, words: readonly string[]): boolean {
  const hay = `${item.name} ${item.what} ${item.how}`.toLowerCase();
  return words.every((word) => hay.includes(word));
}

/**
 * The groups `query` keeps: in each, the entries holding every word of it, anywhere in the
 * name, what it does or how to reach it (case-insensitive). A group left with none is dropped;
 * an empty query keeps them all.
 */
export function filterTopics(groups: readonly HelpGroup[], query: string): HelpGroup[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return groups
    .map((group) => ({ ...group, entries: group.entries.filter((e) => matches(e, words)) }))
    .filter((group) => group.entries.length > 0);
}
