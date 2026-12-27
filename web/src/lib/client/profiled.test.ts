import { create } from '@bufbuild/protobuf';
import { describe, expect, it } from 'vitest';
import {
  CallResponseSchema,
  ExplainApiResponseSchema,
  type CallRequest,
  type ExplainApiRequest,
} from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { ProjectStatus } from '#lib/shell/project.svelte.ts';
import { fakeEngine } from '#lib/testing/engine.ts';
import { profiled } from './profiled.ts';

function engine() {
  const calls: CallRequest[] = [];
  const explains: ExplainApiRequest[] = [];
  const client = fakeEngine({
    call: (request) => {
      calls.push(request);
      return create(CallResponseSchema, {});
    },
    explainApi: (request) => {
      explains.push(request);
      return create(ExplainApiResponseSchema, { curl: 'curl x' });
    },
    // eslint-disable-next-line require-yield -- the stream only records what it was asked
    async *callStream(request) {
      calls.push(request.call ?? ({} as CallRequest));
    },
  });
  return { client, calls, explains };
}

describe('profiled', () => {
  it('sends a call, its explain and a stream under the active profiles', async () => {
    const { client, calls, explains } = engine();
    let active = ['staging', 'eu'];
    const under = profiled(client, () => active);
    await under.call({ api: 'users#get' });
    await under.explainApi({ api: 'users#get' });
    for await (const _ of under.callStream({ call: { api: 'events#watch' } })) void _;
    expect(calls.map((c) => c.profiles)).toEqual([
      ['staging', 'eu'],
      ['staging', 'eu'],
    ]);
    expect(explains.map((e) => e.profiles)).toEqual([['staging', 'eu']]);
    active = ['dev'];
    await under.call({ api: 'users#get' });
    expect(calls.at(-1)?.profiles).toEqual(['dev']);
  });

  it('keeps profiles a request names, and sends none when none is active', async () => {
    const { client, calls } = engine();
    const under = profiled(client, () => []);
    await under.call({ api: 'a#b', profiles: ['prod'] });
    await under.call({ api: 'a#b' });
    expect(calls.map((c) => c.profiles)).toEqual([['prod'], []]);
  });

  it('sends under `vc ui --profile staging`, not the config default dev (D1729)', async () => {
    const { client, calls } = engine();
    const project = new ProjectStatus(
      fakeEngine({
        getProject: () => ({
          profiles: ['dev', 'staging'],
          defaultProfile: 'dev',
          activeProfiles: ['staging'],
        }),
      }),
    );
    await project.load();
    await profiled(client, () => project.active).call({ api: 'users#get' });
    expect(calls.map((c) => c.profiles)).toEqual([['staging']]);
  });

  it('passes the other RPCs through as they are', () => {
    const { client } = engine();
    expect(profiled(client, () => ['dev']).listDefinitions).toBe(client.listDefinitions);
  });
});
