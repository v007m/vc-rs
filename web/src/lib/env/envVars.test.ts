import { describe, expect, it, vi } from 'vitest';
import { ConnectError } from '@connectrpc/connect';
import type { Explained, SettingsPort } from '#lib/settings/port.ts';
import { EnvVars } from './envVars.svelte.ts';

function port(explain: SettingsPort['explain']): Pick<SettingsPort, 'explain'> {
  return { explain };
}

const staging: Explained = {
  values: [{ key: 'vars.baseUrl', layers: [{ value: 'https://s', source: 'profile staging' }] }],
  notices: [],
};

describe('EnvVars', () => {
  it('explains the active profiles and keeps their values', async () => {
    const explain = vi.fn<SettingsPort['explain']>().mockResolvedValue(staging);
    const env = new EnvVars(port(explain));
    await env.load(['staging', 'eu']);
    expect(explain).toHaveBeenCalledWith(['staging', 'eu']);
    expect(env.values).toEqual(staging.values);
    expect(env.vars).toEqual([
      { name: 'baseUrl', value: 'https://s', from: 'staging', secret: false },
    ]);
    expect(env.loading).toBe(false);
    expect(env.error).toBeUndefined();
  });

  it('keeps only the answer for the profiles asked last', async () => {
    let first: (value: Explained) => void = () => {};
    const explain = vi
      .fn<SettingsPort['explain']>()
      .mockReturnValueOnce(new Promise((resolve) => (first = resolve)))
      .mockResolvedValueOnce(staging);
    const env = new EnvVars(port(explain));
    const slow = env.load(['dev']);
    await env.load(['staging']);
    first({ values: [{ key: 'vars.old', layers: [] }], notices: [] });
    await slow;
    expect(env.values).toEqual(staging.values);
    expect(env.loading).toBe(false);
  });

  it('says why when the engine refuses, and clears it on the next answer', async () => {
    const explain = vi
      .fn<SettingsPort['explain']>()
      .mockRejectedValueOnce(new ConnectError('no such profile'))
      .mockResolvedValueOnce(staging);
    const env = new EnvVars(port(explain));
    await env.load(['nope']);
    expect(env.error).toBe('no such profile');
    expect(env.loading).toBe(false);
    await env.load(['staging']);
    expect(env.error).toBeUndefined();
  });
});
