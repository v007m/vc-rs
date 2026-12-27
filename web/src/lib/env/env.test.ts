import { describe, expect, it } from 'vitest';
import type { ConfigValue } from '#lib/settings/port.ts';
import {
  activeLabel,
  activeVars,
  globalsCount,
  isEnvKey,
  isLive,
  layerName,
  matching,
} from './env.ts';

const values: ConfigValue[] = [
  { key: 'defaults.timeout', layers: [{ value: '30s', source: 'built-in' }] },
  {
    key: 'vars.baseUrl',
    layers: [
      { value: 'https://staging.example', source: 'profile staging' },
      { value: 'http://localhost', source: 'vibranium.config.yaml' },
    ],
  },
  { key: 'vars.token', layers: [{ value: '••••', source: 'profile staging' }] },
  { key: 'vars.timeoutMs', layers: [{ value: '500', source: 'the user config' }] },
  {
    key: 'vars.region',
    layers: [
      { value: 'eu', source: 'vibranium.config.yaml' },
      { value: 'us', source: 'the user config' },
    ],
  },
  { key: 'vars.empty', layers: [] },
];

describe('matching', () => {
  it('keeps the profiles whose ID holds the query, case ignored, in order', () => {
    expect(matching(['dev', 'staging', 'prodEu', 'prod'], ' PRO ')).toEqual(['prodEu', 'prod']);
    expect(matching(['dev', 'staging'], '')).toEqual(['dev', 'staging']);
    expect(matching(['dev'], 'x')).toEqual([]);
  });
});

describe('isLive', () => {
  it('reads prod and words starting with it as live data (D504)', () => {
    expect(isLive('prod')).toBe(true);
    expect(isLive('prodEu')).toBe(true);
    expect(isLive('production')).toBe(true);
    expect(isLive('preprod')).toBe(false);
    expect(isLive('staging')).toBe(false);
    expect(isLive(undefined)).toBe(false);
  });
});

describe('layerName', () => {
  it('names the user config Globals, a profile by its ID and the config file config', () => {
    expect(layerName('the user config')).toBe('Globals');
    expect(layerName('profile euWest')).toBe('euWest');
    expect(layerName('vibranium.config.yaml')).toBe('config');
    expect(layerName('vibranium.config.yaml, profile dev')).toBe('dev');
    expect(layerName('.env')).toBe('.env');
  });
});

describe('activeVars', () => {
  it('gives each var its winning value and layer, and skips settings', () => {
    expect(activeVars(values)).toEqual([
      { name: 'baseUrl', value: 'https://staging.example', from: 'staging', secret: false },
      { name: 'token', value: '••••', from: 'staging', secret: true },
      { name: 'timeoutMs', value: '500', from: 'Globals', secret: false },
      { name: 'region', value: 'eu', from: 'config', secret: false },
    ]);
  });
});

describe('globalsCount', () => {
  it('counts the vars the user config sets, won or not', () => {
    expect(globalsCount(values)).toBe(2);
    expect(globalsCount([])).toBe(0);
  });
});

describe('activeLabel', () => {
  it('joins the active profiles with +, and shows a dash for none', () => {
    expect(activeLabel(['dev', 'euWest'])).toBe('dev + euWest');
    expect(activeLabel(['dev'])).toBe('dev');
    expect(activeLabel([])).toBe('—');
  });
});

describe('isEnvKey', () => {
  const key = (init: Partial<KeyboardEventInit>) => new KeyboardEvent('keydown', init);
  it('is ⌘E on Apple and Ctrl+E elsewhere, read by code', () => {
    expect(isEnvKey(key({ code: 'KeyE', metaKey: true }), true)).toBe(true);
    expect(isEnvKey(key({ code: 'KeyE', ctrlKey: true }), false)).toBe(true);
    expect(isEnvKey(key({ code: 'KeyE', ctrlKey: true }), true)).toBe(false);
    expect(isEnvKey(key({ code: 'KeyE', metaKey: true, shiftKey: true }), true)).toBe(false);
    expect(isEnvKey(key({ code: 'KeyE', metaKey: true, altKey: true }), true)).toBe(false);
    expect(isEnvKey(key({ code: 'KeyR', metaKey: true }), true)).toBe(false);
  });
});
