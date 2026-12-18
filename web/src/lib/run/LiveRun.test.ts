import { render, screen, within } from '@testing-library/svelte';
import { beforeAll, expect, it, vi } from 'vitest';
import {
  GateVerdict,
  RunStatus,
  SummaryStatus,
  TestStatus,
} from '#lib/gen/vibranium/results/v1/results_pb.ts';
import { noRunsSeams } from '#lib/history/seams.ts';
import { events, fakeEngine } from '#lib/testing/engine.ts';
import { stubResizeObserver } from '#lib/testing/layout.ts';
import LiveRun from './LiveRun.svelte';
import { RunSession } from './session.svelte.ts';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

beforeAll(stubResizeObserver);

const summarised = events(
  { case: 'runStarted', value: { files: 1, instances: 2 } },
  {
    case: 'testFinished',
    value: { test: { id: 'a#answers', label: 'a#answers [mood=calm]', status: TestStatus.PASSED } },
  },
  {
    case: 'summaryFinished',
    value: {
      summary: {
        test: 'a#answers',
        status: SummaryStatus.FAILED,
        cells: ['mood=calm', 'mood=terse'].map((label, cell) => ({
          cell,
          label,
          entries: [{ label: 'grounded', stats: [{ reducer: 'passRate', value: 0.5 }] }],
          gates: [
            {
              target: 'scores.grounded.passRate',
              expected: '{"$gte":0.9}',
              verdict: GateVerdict.FAIL,
            },
          ],
        })),
        failure: { message: 'expected ≥0.9, got 0.50 (V5150)' },
        planned: 2,
        ran: 2,
      },
    },
  },
  {
    case: 'runFinished',
    value: { status: RunStatus.FAILED, totals: { passed: 1, summariesFailed: 1 } },
  },
);

it('shows each summary as a table of its cells beside the run, and a failed one on its head', async () => {
  const session = new RunSession(
    fakeEngine({
      async *run() {
        for (const event of summarised) yield { event };
      },
    }),
  );
  render(LiveRun, { session, history: noRunsSeams.tests, onrun: () => {} });
  await session.start({});
  const section = await screen.findByRole('region', { name: 'Summaries' });
  const table = within(section).getByRole('table');
  expect(within(table).getByRole('columnheader', { name: 'mood=terse' })).toBeTruthy();
  expect(within(table).getAllByText('0.50 ✕ ≥0.9')).toHaveLength(2);
  expect(within(section).getByRole('note').textContent).toContain('V5150');
  expect(screen.getByText('1 summary failed')).toBeTruthy();
});

it("shows a finished test's looped call under a Conversation tab", async () => {
  const looped = events(
    { case: 'runStarted', value: { files: 1, instances: 1 } },
    {
      case: 'conversed',
      value: {
        action: { label: 'chat' },
        owner: { kind: { case: 'instance', value: 0 } },
        transcript: { stopped: 'answered', elapsedMs: 900n, opening: 'where is 4411', usage: '{}' },
      },
    },
    {
      case: 'testFinished',
      value: { test: { id: 'a#talks', label: 'a#talks', status: TestStatus.PASSED }, instance: 0 },
    },
  );
  const session = new RunSession(
    fakeEngine({
      async *run() {
        for (const event of looped) yield { event };
      },
    }),
  );
  render(LiveRun, { session, history: noRunsSeams.tests, onrun: () => {} });
  await session.start({});
  const tab = await screen.findByRole('tab', { name: /Conversation/ });
  tab.click();
  const talk = await screen.findByRole('region', { name: 'chat' });
  expect(within(talk).getByText('answered')).toBeTruthy();
  expect(within(talk).getByText('where is 4411')).toBeTruthy();
});
