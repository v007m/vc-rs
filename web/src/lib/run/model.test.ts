import { describe, expect, it } from 'vitest';
import { SummaryStatus, TestStatus } from '#lib/gen/vibranium/results/v1/results_pb.ts';
import { events } from '#lib/testing/engine.ts';
import { apply, eventCap, startingRun, type RunView } from './model.ts';

function play(view: RunView, ...kinds: Parameters<typeof events>): RunView {
  return events(...kinds).reduce(apply, view);
}

const finished = (id: string, instance: number | undefined) =>
  ({
    case: 'testFinished',
    value: { test: { id, label: 'same', status: TestStatus.PASSED, durationMs: 7 }, instance },
  }) as const;

describe('run model', () => {
  it('finds each finished test by its plan instance, whatever its label', () => {
    const view = play(
      startingRun(),
      {
        case: 'runPlanned',
        value: {
          instances: [
            { instance: 1, test: 'users.crud#rejects', label: '', exampleRow: 0 },
            { instance: 2, test: 'users.crud#rejects', label: '', exampleRow: 1 },
            { instance: 3, test: 'users.crud#lists', label: 'same' },
            { instance: 4, test: 'users.crud#lists', label: 'same', repeatIndex: 1 },
            { instance: 5, test: 'orders.crud#lists', label: 'same' },
          ],
        },
      },
      { case: 'actionStarted', value: { owner: { kind: { case: 'instance', value: 2 } } } },
      finished('users.crud#rejects', 2),
      finished('users.crud#lists', 4),
      finished('orders.crud#lists', 5),
      finished('orders.crud#skipped', undefined),
    );
    expect(view.plan.map((row) => [row.instance, row.label, row.state, row.ms])).toEqual([
      [1, 'users.crud#rejects', 'queued', undefined],
      [2, 'users.crud#rejects', 'passed', 7],
      [3, 'same', 'queued', undefined],
      [4, 'same', 'passed', 7],
      [5, 'same', 'passed', 7],
    ]);
    expect(view.counts.passed).toBe(4);
    expect(view.finished.map((test) => test.id)).toEqual([
      'users.crud#rejects',
      'users.crud#lists',
      'orders.crud#lists',
      'orders.crud#skipped',
    ]);
  });

  it('takes the history id and the HTML report path from the report, and a new run forgets them', () => {
    const htmlReport = '.vibranium\\reports\\3\\index.html';
    const view = play(startingRun(), { case: 'report', value: { exit: 0, run: 3n, htmlReport } });
    expect([view.runId, view.exit, view.htmlReport]).toEqual([3n, 0, htmlReport]);
    expect(startingRun().htmlReport).toBeUndefined();
  });

  it('takes the run’s rollup by tag from the report, and a new run has none', () => {
    const byTag = [
      { namespace: 'owasp', rows: [{ tag: 'owasp-llm01', tests: 1, totals: { failed: 1 } }] },
    ];
    const view = play(startingRun(), { case: 'report', value: { exit: 1, byTag } });
    expect(
      view.byTag.map(({ namespace, rows }) => [namespace, rows[0]?.tag, rows[0]?.failed]),
    ).toEqual([['owasp', 'owasp-llm01', 1]]);
    expect(startingRun().byTag).toEqual([]);
  });

  it('keeps the last lines of a long stream and counts the rest', () => {
    const files = Array.from({ length: eventCap * 5 }, (_, i) => ({
      case: 'fileStarted' as const,
      value: { file: `f${i}` },
    }));
    const view = play(startingRun(), ...files);
    expect(view.events).toHaveLength(eventCap);
    expect(view.dropped).toBe(eventCap * 4);
    expect(view.events.at(-1)?.who).toBe(`f${eventCap * 5 - 1}`);
    expect(view.events[0]?.who).toBe(`f${eventCap * 4}`);
  });

  it('keeps each summary as its grid in the order it came, and counts the failed ones', () => {
    const summary = (test: string, status: SummaryStatus) => ({
      case: 'summaryFinished' as const,
      value: { summary: { test, status, cells: [{ label: '' }], planned: 2, ran: 2 } },
    });
    const view = play(
      startingRun(),
      summary('orders.flow#placesOrder', SummaryStatus.PASSED),
      finished('users.crud#lists', undefined),
      summary('users.crud#lists', SummaryStatus.FAILED),
    );
    expect(view.summaries.map((grid) => [grid.test, grid.status, grid.head])).toEqual([
      ['orders.flow#placesOrder', 'passed', '2 instances'],
      ['users.crud#lists', 'failed', '2 instances'],
    ]);
    expect(view.summariesFailed).toBe(1);
    expect(view.events.at(-1)).toMatchObject({ level: 'error', who: 'users.crud#lists' });
    expect(view.events.at(-1)?.message).toBe('summary failed');
    expect(startingRun().summaries).toEqual([]);
  });

  it("keeps each instance's conversations, the last of each action, until the test finishes", () => {
    const talk = (instance: number, label: string, stopped: string) => ({
      case: 'conversed' as const,
      value: {
        action: { label },
        owner: { kind: { case: 'instance' as const, value: instance } },
        transcript: { stopped, elapsedMs: 5n, usage: '{}' },
      },
    });
    const view = play(
      startingRun(),
      talk(2, 'chat', 'max'),
      talk(2, 'chat', 'answered'),
      talk(2, 'other', 'until'),
      talk(3, 'chat', 'error'),
      finished('users.crud#lists', 2),
      finished('users.crud#skipped', undefined),
    );
    expect(view.talks.map((talks) => talks.map((t) => [t.action, t.stopped]))).toEqual([
      [
        ['chat', 'answered'],
        ['other', 'until'],
      ],
      [],
    ]);
    expect([...view.talking.keys()]).toEqual([3]);
  });
});
