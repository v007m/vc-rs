// The run's rollup by tag (D1452, D1498): each tag of a namespace with its registry title, the
// tests it is on and their instances by status. The HTML report reads it ready-made from its
// data (html_data.rs); the run views from the wire's `TagRollup`. Display only, never a gate.

import type { TagRollup as WireRollup } from '#lib/gen/vibranium/results/v1/results_pb.ts';

/** One tag's counts, flat as vc-model's `TagRow` serializes them. */
export type TagRow = Readonly<{
  tag: string;
  /** Its title when a known namespace lists it: `Prompt Injection`. */
  title?: string | null;
  tests: number;
  passed: number;
  failed: number;
  blocked: number;
  flaky: number;
  skipped: number;
  allowedFailures?: number;
  summariesFailed?: number;
}>;

/** One namespace's rows, in tag order. */
export type TagRollup = Readonly<{ namespace: string; rows: readonly TagRow[] }>;

/** The instances a row counts, skipped tests included. */
export function instances(row: TagRow): number {
  const { passed, failed, blocked, flaky, skipped } = row;
  return passed + failed + blocked + flaky + skipped + (row.allowedFailures ?? 0);
}

const plural = (count: number, word: string): string => `${count} ${word}${count === 1 ? '' : 's'}`;

/**
 * `2 tests · 3 instances · 2 passed · 1 failed`, as `vc run --by-tag` words a row: the counts
 * after `passed` only when not zero, as vc-model's `Totals::summary`.
 */
export function rowLine(row: TagRow): string {
  const others: [number, string][] = [
    [row.failed, 'failed'],
    [row.blocked, 'blocked'],
    [row.skipped, 'skipped'],
    [row.flaky, 'flaky'],
    [row.allowedFailures ?? 0, 'allowed to fail'],
  ];
  const words = [
    plural(row.tests, 'test'),
    plural(instances(row), 'instance'),
    `${row.passed} passed`,
  ];
  for (const [count, word] of others) if (count > 0) words.push(`${count} ${word}`);
  const summaries = row.summariesFailed ?? 0;
  if (summaries > 0) words.push(`${summaries} ${summaries === 1 ? 'summary' : 'summaries'} failed`);
  return words.join(' · ');
}

/** The wire's rollup as the views read it. */
export function tagRollup(wire: WireRollup): TagRollup {
  return {
    namespace: wire.namespace,
    rows: wire.rows.map((row) => ({
      tag: row.tag,
      title: row.title ?? null,
      tests: row.tests,
      passed: row.totals?.passed ?? 0,
      failed: row.totals?.failed ?? 0,
      blocked: row.totals?.blocked ?? 0,
      flaky: row.totals?.flaky ?? 0,
      skipped: row.totals?.skipped ?? 0,
      allowedFailures: row.totals?.allowedFailures ?? 0,
      summariesFailed: row.totals?.summariesFailed ?? 0,
    })),
  };
}

/** A known namespace's tag as the server sends it (D1520): its registry title and link. */
export type KnownTag = Readonly<{ tag: string; title?: string | null; link: string }>;

/** A tag as a chip: a known tag carries its registry title and its taxonomy link. */
export type TagChip = Readonly<{ tag: string; title?: string; link?: string }>;

/** Only an `https:` link is followed: the report's data is untrusted text. */
function safeLink(link: string): string | undefined {
  try {
    return new URL(link).protocol === 'https:' ? link : undefined;
  } catch {
    return undefined;
  }
}

/** `tags` in order as chips, each one `known` lists with its title and link. */
export function tagChips(tags: readonly string[], known: readonly KnownTag[]): TagChip[] {
  const byTag = new Map(known.map((entry) => [entry.tag, entry]));
  return tags.map((tag) => {
    const entry = byTag.get(tag);
    if (!entry) return { tag };
    return { tag, title: entry.title ?? undefined, link: safeLink(entry.link) };
  });
}
