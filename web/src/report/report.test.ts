import { render, screen, within } from '@testing-library/svelte';
import { userEvent } from '@testing-library/user-event';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import type { IndexRow, Summary } from './data.ts';
import ReportView from './Report.svelte';
import { Report } from './report.svelte.ts';

const summary: Summary = {
  run: { id: 4, status: 'failed', startedMs: 0, durationMs: 900, profiles: ['dev'], seed: 7 },
  totals: { passed: 1, failed: 1 },
  lifecycle: [{ label: 'cleanup deleteUser', status: 'failed', message: '<b>500</b>' }],
  teardownFailures: [
    { block: 'afterAll', file: 'users.crud', message: 'expected 204, got 500' },
    { block: 'afterRun', file: null, message: 'timed out' },
  ],
  files: ['users.crud'],
  shardSize: 500,
  judges: { calls: 3, cached: 1, cost: 0.0213, unknown: 2, refused: 1, budgetSpent: true },
};
const index: IndexRow[] = [
  ['Creates one', null, 0, 'passed', 12, []],
  ['Rejects <img src=x onerror=alert(1)>', null, 0, 'failed', 3, ['smoke', 'owasp-llm01']],
];
const tests = {
  '1': {
    location: null,
    blockedBy: null,
    reason: null,
    message: 'expected 400, got 200',
    checks: [
      { label: 'status', passed: false, expected: '400', actual: '200', location: null },
      {
        label: 'expect.scores.namesRome',
        passed: false,
        expected: '{"$gte":1}',
        actual: '0',
        location: null,
        score: {
          scorer: 'match',
          value: 0,
          verdict: 'fail',
          threshold: 1,
          gates: true,
          reason: 'the answer does not match "Rome"',
          raw: null,
        },
      },
    ],
    exchanges: [
      {
        method: 'GET',
        url: 'http://x/events',
        status: 200,
        ms: 4,
        requestHeaders: [],
        responseHeaders: [],
        requestBody: null,
        responseBody: null,
        messages: 'm1',
        truncated: true,
        asked: [
          {
            pipe: 'paraphrase',
            api: 'rewriters#mini',
            model: null,
            variant: 3,
            cached: false,
            cost: 0.0015,
            rewritesHash: '0123456789ab',
          },
        ],
      },
    ],
    conversations: [
      {
        action: 'chat',
        headline: '1 turn · 1 tool call (lookupOrder) · max · 812ms',
        transcript: {
          stopped: 'max',
          elapsedMs: 812,
          opening: 'Where is <b>4411</b>?',
          turns: [
            {
              text: '',
              finishReason: 'tool_calls',
              elapsedMs: 812,
              usage: { inputTokens: 210, outputTokens: 18 },
              cost: 0.0004,
              tools: [
                { name: 'lookupOrder', args: { orderId: '4411' }, result: { status: 'ok' }, error: null, kind: 'result' },
              ],
              user: null,
            },
          ],
          usage: {},
          cost: 0.0004,
          user: null,
        },
      },
    ],
  },
};

beforeAll(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe(): void {}
      unobserve(): void {}
      disconnect(): void {}
    },
  );
});

async function rendered(head: Summary = summary) {
  const data: Record<string, unknown> = {
    summary: head,
    index,
    'tests/0': tests,
    'bodies/m1': '[{"id":"1","text":"1"}]',
  };
  const report = new Report({ get: (key) => Promise.resolve(data[key]) }, () => {});
  await report.start();
  render(ReportView, { report });
  return { report, user: userEvent.setup() };
}

describe('Report', () => {
  it('shows the run, its totals and its lifecycle as text', async () => {
    await rendered();
    expect(screen.getByRole('heading', { name: 'Run #4' })).toBeTruthy();
    expect(screen.getByRole('img').getAttribute('aria-label')).toMatch(/^1 passed, 1 failed/);
    expect(screen.getByText(/cleanup deleteUser: <b>500<\/b>/)).toBeTruthy();
    expect(screen.getByText('2 of 2 tests')).toBeTruthy();
    expect(screen.getByText('judges: 3 calls · 1 cached · $0.0213 · 2 unknown · 1 refused')).toBeTruthy();
    expect(screen.getByRole('alert').textContent).toBe(
      'teardown failed: afterAll in users.crud, afterRun',
    );
  });

  it('filters by outcome and opens a test, rendering its label as text', async () => {
    const { user } = await rendered();
    const status = screen.getByRole('group', { name: 'Status' });
    await user.click(within(status).getByRole('button', { name: 'failed' }));
    expect(within(status).getByRole('button', { name: 'failed' }).getAttribute('aria-pressed')).toBe(
      'true',
    );
    expect(screen.getByText('1 of 2 tests')).toBeTruthy();
    await user.click(screen.getByRole('option'));
    const detail = await screen.findByRole('region', { name: /^Rejects <img/ });
    expect(detail.querySelector('img')).toBeNull();
    const checks = within(detail).getByRole('list', { name: 'Checks' }).textContent ?? '';
    expect(checks).toContain('400');
    expect(checks).toMatch(/score\s*0\.00/);
    expect(checks).toContain('the answer does not match "Rome"');
  });

  it('shows a stream call\'s messages when its exchange is opened', async () => {
    const { user } = await rendered();
    const failed = screen.getAllByRole('option').find((option) => option.textContent?.includes('Rejects'));
    if (failed === undefined) throw new Error('no failed test listed');
    await user.click(failed);
    const detail = await screen.findByRole('region', { name: /^Rejects <img/ });
    await user.click(within(detail).getByText('GET http://x/events'));
    expect(await within(detail).findByText(/"text": "1"/)).toBeTruthy();
    expect(within(detail).getByText('Messages')).toBeTruthy();
    expect(within(detail).getByText(/Bodies and messages were cut/)).toBeTruthy();
    const asked = within(detail).getByRole('list', { name: 'Rewrites asked' });
    expect(asked.textContent).toBe(
      'paraphrase rewriters#mini · variant 3 · $0.0015 · rewrites 0123456789ab',
    );
  });

  it('shows each summary as a table of its cells, its gate marks and why it failed', async () => {
    await rendered({
      ...summary,
      totals: { passed: 1, failed: 1, summariesFailed: 1 },
      summaries: [
        {
          label: 'users.crud#listsUsers › summary',
          test: 'users.crud#listsUsers',
          status: 'failed',
          head: '2 cells · 240 instances',
          columns: ['model=gpt-6', 'model=<b>x</b>'],
          rows: [
            { label: 'grounded', measure: 'n', values: ['40 rows · 119 samples', '40 rows · 119 samples'] },
            { label: '', measure: 'passRate', values: ['0.93 ✓ ≥0.9', '0.88 ✕ ≥0.9 at lower 0.79'] },
          ],
          message: 'summary.scores.grounded.passRate: expected ≥0.9 (V5150)',
        },
        {
          label: 'b › summary',
          test: 'b',
          // an unknown word from the data reads as partial
          status: 'odd' as 'partial',
          head: '',
          columns: [''],
          rows: [],
          message: null,
        },
      ],
    });
    expect(screen.getByText('1 summary failed')).toBeTruthy();
    const section = screen.getByRole('region', { name: 'Summaries' });
    const table = within(section).getAllByRole('table')[0];
    if (table === undefined) throw new Error('no table');
    expect(within(table).getByRole('columnheader', { name: 'model=<b>x</b>' })).toBeTruthy();
    expect(table.querySelector('b')).toBeNull();
    const failed = within(table).getByText('0.88 ✕ ≥0.9 at lower 0.79');
    expect(failed.getAttribute('data-verdict')).toBe('fail');
    expect(within(table).getByText('0.93 ✓ ≥0.9').getAttribute('data-verdict')).toBe('pass');
    expect(within(section).getByRole('note').textContent).toContain('V5150');
    expect(within(section).getByText('not judged')).toBeTruthy();
  });

  it('shows no summaries when the run had none', async () => {
    await rendered();
    expect(screen.queryByRole('region', { name: 'Summaries' })).toBeNull();
    expect(screen.queryByRole('region', { name: 'By tag' })).toBeNull();
  });

  it('shows the run\'s rollup by tag, a namespace with no tag in it said so', async () => {
    const row = { tag: 'owasp-llm07', title: 'System Prompt Leakage', tests: 1, passed: 1, failed: 0, blocked: 0, flaky: 0, skipped: 1, summariesFailed: 0 };
    await rendered({
      ...summary,
      byTag: [
        { namespace: 'owasp', rows: [row] },
        { namespace: 'acme-pii', rows: [] },
      ],
    });
    const section = screen.getByRole('region', { name: 'By tag' });
    const owasp = within(section).getByRole('region', { name: 'owasp' });
    expect(within(owasp).getByText('System Prompt Leakage')).toBeTruthy();
    expect(within(owasp).getByText('1 test · 2 instances · 1 passed · 1 skipped')).toBeTruthy();
    const acme = within(section).getByRole('region', { name: 'acme-pii' });
    expect(within(acme).getByText('No test has a tag in it.')).toBeTruthy();
  });

  it('shows a looped call\'s conversation with its stop, its chips and its tool call folded', async () => {
    const { user } = await rendered();
    const failed = screen.getAllByRole('option').find((option) => option.textContent?.includes('Rejects'));
    if (failed === undefined) throw new Error('no failed test listed');
    await user.click(failed);
    const detail = await screen.findByRole('region', { name: /^Rejects <img/ });
    const talk = within(detail).getByRole('region', { name: 'chat' });
    expect(within(talk).getByText('1 turn · 1 tool call (lookupOrder)')).toBeTruthy();
    expect(within(talk).getByText('max').className).toContain('vc-fail');
    expect(within(talk).getByText('Where is <b>4411</b>?')).toBeTruthy();
    expect(talk.querySelector('b')).toBeNull();
    for (const chip of ['812ms', '210/18 tok', '$0.0004']) expect(within(talk).getByText(chip)).toBeTruthy();
    await user.click(within(talk).getByText('lookupOrder'));
    expect(within(talk).getByText(/"orderId": "4411"/)).toBeTruthy();
  });

  it('shows a test\'s tags as chips, a known one with its title linking to its taxonomy', async () => {
    const known = [{ tag: 'owasp-llm01', title: 'Prompt Injection', link: 'https://genai.owasp.org/' }];
    const { user } = await rendered({ ...summary, knownTags: known });
    const failed = screen.getAllByRole('option').find((option) => option.textContent?.includes('Rejects'));
    if (failed === undefined) throw new Error('no failed test listed');
    await user.click(failed);
    const detail = await screen.findByRole('region', { name: /^Rejects <img/ });
    const tags = within(detail).getByRole('list', { name: 'Tags' });
    const link = within(tags).getByRole('link', { name: /owasp-llm01\s+Prompt Injection/ });
    expect(link.getAttribute('href')).toBe('https://genai.owasp.org/');
    expect(within(tags).getByText('smoke').closest('a')).toBeNull();
  });
});
