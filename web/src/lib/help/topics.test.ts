import { describe, expect, it } from 'vitest';
import { spaces } from '#lib/shell/spaces.ts';
import { filterTopics, helpGroups } from './topics.ts';

const text = helpGroups
  .flatMap((group) => group.entries.map((e) => `${e.name} ${e.what} ${e.how}`))
  .join('\n');

describe('help topics (D764)', () => {
  it('covers the shell, every space and the keys, in that order', () => {
    expect(helpGroups.map((group) => group.title)).toEqual([
      'Around every screen',
      'Client',
      'Tests',
      'Runs',
      'Agents',
      'Settings',
      'Keyboard shortcuts',
    ]);
  });

  it('names every sidebar view and every space shortcut', () => {
    for (const space of spaces) {
      expect(text).toContain(`⌘${space.shortcut}`);
      for (const view of space.sections.flatMap((section) => section.views)) {
        expect(text).toContain(view.label);
      }
    }
  });

  it('gives each entry a unique name in its group and all three parts', () => {
    for (const group of helpGroups) {
      const names = group.entries.map((e) => e.name);
      expect(new Set(names).size).toBe(names.length);
      for (const e of group.entries) {
        expect([e.name, e.what, e.how].every((part) => part.trim().length > 0)).toBe(true);
      }
    }
  });

  it('says the Client works before the project is set up (D760)', () => {
    const client = helpGroups.find((group) => group.id === 'client');
    expect(client?.entries[0]?.what).toMatch(/no vibranium\.config\.yaml/);
  });

  it('keeps the entries holding every word, in any part, and drops empty groups', () => {
    const found = filterTopics(helpGroups, '  CRON   github ');
    expect(found.map((group) => [group.id, group.entries.map((e) => e.name)])).toEqual([
      ['runs', ['Schedules']],
    ]);
    expect(filterTopics(helpGroups, '')).toEqual(helpGroups);
    expect(filterTopics(helpGroups, 'zzzz')).toEqual([]);
  });
});
