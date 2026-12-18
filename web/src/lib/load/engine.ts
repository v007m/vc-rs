import type { Client } from '@connectrpc/connect';
import { available, unlessMissing, type Maybe } from '#lib/api/maybe.ts';
import {
  DefinitionKind,
  LoadEnding,
  type EngineService,
  type LoadAi as WireAi,
  type LoadReport as WireReport,
  type LoadScore as WireScore,
  type RunLoadResponse,
} from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import type { LoadTick as WireTick } from '#lib/gen/vibranium/engine/v1/events_pb.ts';
import { RunStatus, type Run } from '#lib/gen/vibranium/results/v1/results_pb.ts';
import {
  loadNotYet,
  type LoadAi,
  type LoadPhase,
  type LoadPort,
  type LoadReport,
  type LoadRun,
  type LoadScore,
  type LoadTick,
  type LoadUpdate,
} from './port.ts';

export type LoadClient = Pick<
  Client<typeof EngineService>,
  'runLoad' | 'getRun' | 'listDefinitions'
>;

const MB = 1024 * 1024;

/** One wire tick as the charts read it; errors become a share of the second's iterations. */
export function tickOf(tick: WireTick): LoadTick {
  const rps = Number(tick.rps);
  const host = tick.host;
  return {
    t: Number(tick.second),
    users: tick.users,
    rps,
    p50: tick.p50Ms,
    p95: tick.p95Ms,
    p99: tick.p99Ms,
    errorRate: rps > 0 ? (Number(tick.errors) / rps) * 100 : 0,
    breaching: tick.breaching,
    host: {
      cpu: host?.cpuPercent,
      memMb: host?.memoryBytes === undefined ? undefined : Number(host.memoryBytes) / MB,
      conns: host?.connections === undefined ? undefined : Number(host.connections),
      late: Number(host?.lateIterations ?? 0n),
    },
  };
}

/** How a load run ended: held, breached (exit 3 or aborted), or stopped (cancelled, blocked). */
export function phaseOf(
  report: Pick<WireReport, 'exit' | 'ending'>,
): Exclude<LoadPhase, 'running'> {
  if (report.exit === 3 || report.ending === LoadEnding.ABORTED) return 'breached';
  if (report.ending === LoadEnding.FINISHED && report.exit === 0) return 'held';
  return 'stopped';
}

const latency = (l: {
  p50Ms: number;
  p90Ms: number;
  p95Ms: number;
  p99Ms: number;
  maxMs: number;
}) => ({
  p50: l.p50Ms,
  p90: l.p90Ms,
  p95: l.p95Ms,
  p99: l.p99Ms,
  max: l.maxMs,
});

const count = (n: bigint | undefined) => (n === undefined ? undefined : Number(n));

/** The `ai` calls as the Report view reads them; first-token times only when a call had them. */
export function aiOf(ai: WireAi | undefined): LoadAi | undefined {
  if (!ai) return undefined;
  const { firstTokenP50Ms: p50, firstTokenP95Ms: p95, firstTokenP99Ms: p99 } = ai;
  return {
    calls: Number(ai.calls),
    firstToken:
      p50 === undefined || p95 === undefined || p99 === undefined ? undefined : { p50, p95, p99 },
    perTokenP95: ai.perTokenP95Ms,
    outputTokens: count(ai.outputTokens),
    outputTokensPerSecond: ai.outputTokensPerSecond,
    cost: ai.cost,
  };
}

const scoreOf = ({
  label,
  samples,
  mean,
  p50,
  p95,
  p99,
  passRate,
  unknown,
}: WireScore): LoadScore => ({
  label,
  samples: Number(samples),
  mean,
  p50,
  p95,
  p99,
  passRate,
  unknown: Number(unknown),
});

/** The wire report as the Report view reads it. */
export function reportOf(report: WireReport): LoadReport {
  return {
    seconds: Number(report.seconds),
    iterations: Number(report.iterations),
    errors: Number(report.errors),
    rps: report.rps,
    iterationsPerSecond: report.iterationsPerSecond,
    latency: latency(report),
    ai: aiOf(report.ai),
    breaches: report.breaches.map(({ metric, test, shown }) => ({ metric, test, shown })),
    tests: report.tests.map((t) => ({
      test: t.test,
      iterations: Number(t.iterations),
      errors: Number(t.errors),
      rps: t.rps,
      iterationsPerSecond: t.iterationsPerSecond,
      latency: latency(t),
      ai: aiOf(t.ai),
      scores: t.scores.map(scoreOf),
    })),
    errorKinds: report.errorKinds.map((k) => ({ ...k, count: Number(k.count) })),
    blocked: report.blocked,
    seed: String(report.seed),
    notices: report.notices,
  };
}

function updateOf(response: RunLoadResponse): LoadUpdate | undefined {
  const { kind } = response;
  if (kind.case === 'tick') return { tick: tickOf(kind.value) };
  if (kind.case !== 'report') return undefined;
  const id = kind.value.run === undefined ? undefined : Number(kind.value.run);
  return { finished: phaseOf(kind.value), id, report: reportOf(kind.value) };
}

async function* updates(
  first: IteratorResult<RunLoadResponse>,
  rest: AsyncIterator<RunLoadResponse>,
): AsyncGenerator<LoadUpdate> {
  for (let next = first; !next.done; next = await rest.next()) {
    const update = updateOf(next.value);
    if (update) yield update;
  }
}

const storedPhase: Readonly<Record<RunStatus, LoadPhase>> = {
  [RunStatus.UNSPECIFIED]: 'stopped',
  [RunStatus.PASSED]: 'held',
  [RunStatus.FAILED]: 'breached',
  [RunStatus.CANCELLED]: 'stopped',
};

/** A stored load run: the history keeps its verdict, not its ticks (D677). */
function storedRun(run: Run): LoadRun {
  return {
    id: Number(run.id),
    file: run.selector,
    profile: run.profiles.join(', '),
    startedMs: Number(run.startedMs),
    plannedS: 0,
    phase: storedPhase[run.status] ?? 'stopped',
    thresholds: [],
    ticks: [],
  };
}

/** The load port over `RunLoad` (D678), `GetRun` and the project's load files. */
export function engineLoadPort(client: LoadClient, now: () => number = Date.now): LoadPort {
  return {
    start: (file, signal) =>
      unlessMissing(loadNotYet, async () => {
        const stream = client.runLoad({ scenario: file }, { signal })[Symbol.asyncIterator]();
        const first = await stream.next();
        const run: LoadRun = {
          file,
          profile: '',
          startedMs: now(),
          plannedS: 0,
          phase: 'running',
          thresholds: [],
          ticks: [],
        };
        return { run, updates: updates(first, stream) };
      }),
    stored: async (id): Promise<Maybe<LoadRun>> => {
      const { run } = await client.getRun({ id: BigInt(id) });
      if (!run) throw new Error(`Run #${id} is not in the history.`);
      return available(storedRun(run));
    },
    scenarios: () =>
      unlessMissing(loadNotYet, async () => {
        const { definitions } = await client.listDefinitions({ kind: DefinitionKind.FILES });
        return definitions.filter((d) => /\.load\.(yaml|json)$/.test(d.path)).map((d) => d.id);
      }),
  };
}
