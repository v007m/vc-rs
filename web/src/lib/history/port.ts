import type { Client } from '@connectrpc/connect';
import { checkLine, exchangeLine } from '#lib/api/results.ts';
import { summaryGrid } from '#lib/api/summary.ts';
import type { EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import {
  RunStatus,
  TestStatus,
  type Run,
  type Test,
} from '#lib/gen/vibranium/results/v1/results_pb.ts';
import type { Counts, Status } from '#lib/results/status.ts';
import type { SummaryGrid } from '#lib/results/summary.ts';
import { tagRollup, type TagRollup } from '#lib/results/tags.ts';
import { wireConversation, type Conversation } from '#lib/results/transcript.ts';
import type { CheckLine, ExchangeLine, TestRow } from '#lib/results/types.ts';

/** How a stored run ended; `unfinished` while it is going or when it never finished. */
export type RunOutcome = 'passed' | 'failed' | 'cancelled' | 'unfinished';

/** A run as the history keeps it (`ListRuns`, `GetRun`). */
export type RunLine = Readonly<{
  id: number;
  /** `run`, `load` and so on. */
  kind: string;
  startedMs: number;
  /** Absent while the run is going or when it never finished. */
  durationMs?: number;
  profiles: readonly string[];
  selector: string;
  branch?: string;
  commit?: string;
  outcome: RunOutcome;
  counts: Counts;
}>;

/** One stored test instance: its list row, why it did not pass, its checks and exchanges. */
export type TestDetail = Readonly<{
  row: TestRow;
  /** The test's full ID, for running it again. */
  id: string;
  attempts: number;
  failure?: string;
  blockedBy?: string;
  reason?: string;
  checks: readonly CheckLine[];
  exchanges: readonly ExchangeLine[];
  /** Its looped calls' conversations (D1368), a stored run's from its snapshot. */
  conversations?: readonly Conversation[];
}>;

/** A stored run, its tests, and the summaries and rollup by tag its snapshot keeps (D1340, D1452). */
export type StoredRun = Readonly<{
  run: RunLine;
  tests: readonly TestDetail[];
  summaries: readonly SummaryGrid[];
  byTag: readonly TagRollup[];
}>;

/** Which runs a listing keeps (`ListRuns`): one kind, profile, branch or schedule; absent keeps all. */
export type RunScope = Readonly<{
  kind?: string;
  profile?: string;
  branch?: string;
  /** The schedule that started the runs (D705). */
  schedule?: string;
}>;

/** What the Runs screen asks of the history. Every value is already masked by the engine. */
export interface HistoryPort {
  /** The newest `limit` runs in `scope` (every run without one), newest first. */
  runs(limit: number, scope?: RunScope): Promise<RunLine[]>;
  /** One run by its number, with its tests. */
  run(id: number): Promise<StoredRun>;
}

export const outcomes: Readonly<Record<RunStatus, RunOutcome>> = {
  [RunStatus.UNSPECIFIED]: 'unfinished',
  [RunStatus.PASSED]: 'passed',
  [RunStatus.FAILED]: 'failed',
  [RunStatus.CANCELLED]: 'cancelled',
};

const statuses: Readonly<Record<TestStatus, Status>> = {
  [TestStatus.UNSPECIFIED]: 'skipped',
  [TestStatus.PASSED]: 'passed',
  [TestStatus.FAILED]: 'failed',
  [TestStatus.BLOCKED]: 'blocked',
  [TestStatus.FLAKY]: 'flaky',
  [TestStatus.SKIPPED]: 'skipped',
  // It ran and did not pass (D294); the allowed-failure badge comes with D248's web side.
  [TestStatus.ALLOWED_FAILURE]: 'failed',
};

/** A stored test status as the screens show it. */
export function statusOf(status: TestStatus): Status {
  return statuses[status] ?? 'skipped';
}

/** A results `Run` as the history lists it. */
export function runLine(run: Run): RunLine {
  const { passed = 0, failed = 0, blocked = 0, flaky = 0, skipped = 0 } = run.totals ?? {};
  const finished =
    run.finishedMs === undefined ? {} : { durationMs: Number(run.finishedMs - run.startedMs) };
  return {
    id: Number(run.id),
    kind: run.kind,
    startedMs: Number(run.startedMs),
    ...finished,
    profiles: run.profiles,
    selector: run.selector,
    branch: run.gitBranch,
    commit: run.gitCommit,
    outcome: outcomes[run.status] ?? 'unfinished',
    counts: { passed, failed, blocked, flaky, skipped },
  };
}

/** A results `Test` as a run shows it: stored ones and the live run's finished ones (D634). */
export function testDetail(test: Test): TestDetail {
  return {
    row: {
      key: test.label || test.id,
      label: test.label || test.id,
      file: test.id.split('#')[0] ?? '',
      status: statusOf(test.status),
      ms: test.durationMs,
      tags: [],
    },
    id: test.id,
    attempts: test.attempts,
    failure: test.failure?.message,
    blockedBy: test.blockedBy,
    reason: test.reason ?? test.skipReason,
    checks: test.checks.map(checkLine),
    exchanges: test.exchanges.map(exchangeLine),
  };
}

/** The port over the engine client's ListRuns and GetRun. */
export function enginePort(
  client: Pick<Client<typeof EngineService>, 'listRuns' | 'getRun'>,
): HistoryPort {
  return {
    async runs(limit, scope = {}) {
      const { runs } = await client.listRuns({ limit, ...scope });
      return runs.map(runLine);
    },
    async run(id) {
      const { run, tests, summaries, conversations, byTag } = await client.getRun({
        id: BigInt(id),
      });
      if (!run) throw new Error(`Run #${id} is not in the history.`);
      const talks = conversations.map(({ action, owner, transcript }) => ({
        owner,
        talk: transcript ? wireConversation(action, transcript) : undefined,
      }));
      const held = (label: string): Conversation[] =>
        talks.flatMap(({ owner, talk }) => (owner === label && talk ? [talk] : []));
      return {
        run: runLine(run),
        tests: tests.map((test) => ({ ...testDetail(test), conversations: held(test.label) })),
        summaries: summaries.map(summaryGrid),
        byTag: byTag.map(tagRollup),
      };
    },
  };
}
