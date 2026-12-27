import { describe, expect, it } from 'vitest';
import type { ConfigValue } from '#lib/settings/port.ts';
import { addColumn, addVar, cellKey, gridEdits, gridOf, gridProblem } from './envGrid.ts';

const values: ConfigValue[] = [
  { key: 'defaults.timeout', layers: [{ value: '30s', source: 'built-in' }] },
  {
    key: 'vars.baseUrl',
    layers: [
      { value: 'https://staging', source: 'profile staging' },
      { value: 'http://localhost', source: 'vibranium.config.yaml' },
    ],
  },
  { key: 'vars.token', layers: [{ value: '••••', source: 'profile staging' }] },
  { key: 'vars.region', layers: [{ value: 'eu', source: 'vibranium.config.yaml, profile dev' }] },
];

const grid = () => gridOf(['dev', 'staging'], values);

describe('gridOf', () => {
  it('puts the vars in rows and the config and each profile in columns', () => {
    const g = grid();
    expect(g.columns).toEqual([
      { key: 'base', id: '' },
      { key: '#0', id: 'dev', at: 0 },
      { key: '#1', id: 'staging', at: 1 },
    ]);
    expect(g.vars).toEqual(['baseUrl', 'token', 'region']);
    expect(g.cells).toEqual({
      [cellKey('baseUrl', 'base')]: 'http://localhost',
      [cellKey('baseUrl', '#1')]: 'https://staging',
      [cellKey('token', '#1')]: '••••',
      [cellKey('region', '#0')]: 'eu',
    });
  });

  it('locks masked secrets and values set outside the profile’s own vars', () => {
    expect([...grid().locked].sort()).toEqual([cellKey('region', '#0'), cellKey('token', '#1')]);
  });
});

describe('gridEdits', () => {
  it('finds nothing to write in an untouched grid', () => {
    expect(gridEdits(grid(), grid())).toEqual([]);
  });

  it('sets, adds and removes cells by pointer, config vars at /vars', () => {
    const draft = grid();
    draft.cells[cellKey('baseUrl', 'base')] = 'http://127.0.0.1';
    draft.cells[cellKey('baseUrl', '#0')] = 'http://dev';
    draft.cells[cellKey('baseUrl', '#1')] = '';
    expect(gridEdits(grid(), draft)).toEqual([
      { pointer: '/vars/baseUrl', op: 'set', value: 'http://127.0.0.1' },
      { pointer: '/profiles/0/vars/baseUrl', op: 'set', value: 'http://dev' },
      { pointer: '/profiles/1/vars/baseUrl', op: 'remove' },
    ]);
  });

  it('writes back only the cells edited, trimmed, so an untouched spaced value stays (D1799)', () => {
    const spaced = () =>
      gridOf(
        [],
        [
          { key: 'vars.prefix', layers: [{ value: 'v1 ', source: 'vibranium.config.yaml' }] },
          { key: 'vars.region', layers: [{ value: 'eu', source: 'vibranium.config.yaml' }] },
        ],
      );
    const draft = spaced();
    draft.cells[cellKey('region', 'base')] = '  us  ';
    expect(gridEdits(spaced(), draft)).toEqual([
      { pointer: '/vars/region', op: 'set', value: 'us' },
    ]);
    draft.cells[cellKey('region', 'base')] = 'eu ';
    expect(gridEdits(spaced(), draft)).toEqual([]);
    draft.cells[cellKey('prefix', 'base')] = 'v1';
    expect(gridEdits(spaced(), draft)).toEqual([
      { pointer: '/vars/prefix', op: 'set', value: 'v1' },
    ]);
  });

  it('never writes a locked cell', () => {
    const draft = grid();
    draft.cells[cellKey('token', '#1')] = 'leaked';
    draft.cells[cellKey('region', '#0')] = '';
    expect(gridEdits(grid(), draft)).toEqual([]);
  });

  it('renames a profile, then adds a new one with its vars at the end', () => {
    let draft = grid();
    const dev = draft.columns[1];
    if (dev) draft.columns[1] = { ...dev, id: 'local' };
    draft = addColumn(draft);
    const added = draft.columns.at(-1);
    expect(added).toEqual({ key: '+3', id: '' });
    draft.columns[3] = { key: '+3', id: 'euWest' };
    draft = addVar(draft, 'region2');
    draft.cells[cellKey('baseUrl', '+3')] = 'https://eu';
    draft.cells[cellKey('region2', 'base')] = 'eu';
    expect(gridEdits(grid(), draft)).toEqual([
      { pointer: '/profiles/0/id', op: 'set', value: 'local' },
      { pointer: '/vars/region2', op: 'set', value: 'eu' },
      {
        pointer: '/profiles/-',
        op: 'insert',
        value: { id: 'euWest', vars: { baseUrl: 'https://eu' } },
      },
    ]);
  });

  it('adds a new profile with no vars as its ID alone', () => {
    const draft = addColumn(grid());
    draft.columns[3] = { key: '+3', id: 'qa' };
    expect(gridEdits(grid(), draft)).toEqual([
      { pointer: '/profiles/-', op: 'insert', value: { id: 'qa' } },
    ]);
  });
});

describe('gridProblem', () => {
  it('asks for camelCase, unique environment names and plain variable names', () => {
    const draft = addColumn(grid());
    expect(gridProblem(grid(), draft)).toBe('Name the new environment.');
    draft.columns[3] = { key: '+3', id: 'staging' };
    expect(gridProblem(grid(), draft)).toBe('There is a profile staging already.');
    draft.columns[3] = { key: '+3', id: 'Eu West' };
    expect(gridProblem(grid(), draft)).toBe('Use a camelCase word, such as staging or euWest.');
    draft.columns[3] = { key: '+3', id: 'euWest' };
    expect(gridProblem(grid(), draft)).toBeUndefined();
    expect(gridProblem(grid(), addVar(draft, 'bad name'))).toBe(
      'Use letters, digits and _, such as ordersUrl.',
    );
    expect(gridProblem(grid(), addVar(draft, 'baseUrl'))).toBe(
      'There is a variable baseUrl already.',
    );
  });

  it('holds only the names added or changed here to the rules, so an odd one in the file saves', () => {
    const odd = () =>
      gridOf(
        ['eu_west'],
        [{ key: 'vars.api-url', layers: [{ value: 'http://a', source: 'vibranium.config.yaml' }] }],
      );
    const draft = odd();
    draft.cells[cellKey('api-url', 'base')] = 'http://b';
    expect(gridProblem(odd(), draft)).toBeUndefined();
    const renamed = {
      ...draft,
      columns: draft.columns.map((c) => (c.at === 0 ? { ...c, id: 'eu west' } : c)),
    };
    expect(gridProblem(odd(), renamed)).toBe('Use a camelCase word, such as staging or euWest.');
    expect(gridProblem(odd(), addVar(draft, 'new-url'))).toBe(
      'Use letters, digits and _, such as ordersUrl.',
    );
    expect(gridProblem(odd(), addVar(draft, 'api-url'))).toBe(
      'Use letters, digits and _, such as ordersUrl.',
    );
  });
});
