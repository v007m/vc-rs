import {
  CONFIG_PATH,
  pointerOf,
  profileProblem,
  token,
  varProblem,
  type PointerEdit,
} from '#lib/settings/configEdits.ts';
import { MASKED, type ConfigValue } from '#lib/settings/port.ts';

/**
 * Manage environments (§3.6, D1699): the config's vars as rows and its environments as
 * columns, the first column being the config's own `vars`, like Postman's and Bruno's grids.
 * Only plain values are edited: a masked secret, or a value set outside a profile's own
 * `vars`, is shown locked and never written.
 */

/** A column: `base` for the config's `vars`, `#<at>` for a profile in the file, `+<n>` for a new one. */
export type EnvColumn = Readonly<{ key: string; id: string; at?: number }>;

export type EnvGrid = {
  columns: EnvColumn[];
  vars: string[];
  /** Each value set, by `cellKey(var, column)`. */
  cells: Record<string, string>;
  locked: ReadonlySet<string>;
};

export const BASE = 'base';

/** Where a cell's value is kept in `EnvGrid.cells`; a var name never holds a space. */
export function cellKey(name: string, column: string): string {
  return `${name} ${column}`;
}

/** The column `source` (an `ExplainConfig` layer) writes into, and whether it is locked there. */
function placed(source: string, columns: readonly EnvColumn[]): [EnvColumn, boolean] | undefined {
  if (source === CONFIG_PATH) return columns[0] && [columns[0], false];
  const own = /^profile (\S+)$/.exec(source)?.[1];
  const split = /^vibranium\.config\.yaml, profile (\S+)$/.exec(source)?.[1];
  const column = columns.find((c) => c.at !== undefined && c.id === (own ?? split));
  return column && [column, own === undefined];
}

/** The grid of `profiles` from `values`, every var explained under all of them. */
export function gridOf(profiles: readonly string[], values: readonly ConfigValue[]): EnvGrid {
  const columns: EnvColumn[] = [
    { key: BASE, id: '' },
    ...profiles.map((id, at) => ({ key: `#${at}`, id, at })),
  ];
  const grid: EnvGrid = { columns, vars: [], cells: {}, locked: new Set() };
  const locked = new Set<string>();
  for (const { key, layers } of values) {
    if (!key.startsWith('vars.')) continue;
    const name = key.slice(5);
    grid.vars.push(name);
    for (const { value, source } of layers) {
      const [column, lock] = placed(source, columns) ?? [];
      if (!column) continue;
      grid.cells[cellKey(name, column.key)] = value;
      if (lock || value.includes(MASKED)) locked.add(cellKey(name, column.key));
    }
  }
  return { ...grid, locked };
}

/** `grid` with a new, unnamed environment at the end. */
export function addColumn(grid: EnvGrid): EnvGrid {
  return { ...grid, columns: [...grid.columns, { key: `+${grid.columns.length}`, id: '' }] };
}

/** `grid` with a new variable row named `name`. */
export function addVar(grid: EnvGrid, name: string): EnvGrid {
  return { ...grid, vars: [...grid.vars, name] };
}

/**
 * Why `draft` cannot be saved, if it cannot: a nameless, bad or taken name. Only the names
 * added or changed since `base` was read are held to the rules, so a var or profile the file
 * already names otherwise (`api-url`, `eu_west`) never blocks a save (D1783).
 */
export function gridProblem(base: EnvGrid, draft: EnvGrid): string | undefined {
  const named = draft.columns.slice(1);
  const changed = (column: EnvColumn) =>
    base.columns.find((c) => c.key === column.key)?.id !== column.id || column.at === undefined;
  for (const column of named.filter(changed)) {
    if (column.at === undefined && column.id === '') return 'Name the new environment.';
    const others = named.filter((c) => c !== column).map(({ id }) => ({ id, isDefault: false }));
    const problem = profileProblem(column.id, others);
    if (problem) return problem;
  }
  for (const [i, name] of draft.vars.entries()) {
    if (i < base.vars.length) continue;
    const others = Object.fromEntries(draft.vars.filter((_, j) => j !== i).map((n) => [n, '']));
    const problem = varProblem(name, others);
    if (problem) return problem;
  }
  return undefined;
}

/** The pointer of `name` in an existing column. */
function cellPointer(name: string, column: EnvColumn): string {
  return column.at === undefined
    ? pointerOf(`vars.${name}`)
    : `/profiles/${column.at}/vars/${token(name)}`;
}

/**
 * The set and remove edits for the cells of the config and the profiles already in the file. A
 * cell is edited only when it differs from the value as stored, so only an edited cell is
 * trimmed: an untouched `"v1 "` is never written back as `"v1"`.
 */
function cellEdits(base: EnvGrid, draft: EnvGrid): PointerEdit[] {
  return draft.columns
    .filter((column) => column.key === BASE || column.at !== undefined)
    .flatMap((column) =>
      draft.vars.flatMap((name): PointerEdit[] => {
        const key = cellKey(name, column.key);
        const [was, typed] = [base.cells[key] ?? '', draft.cells[key] ?? ''];
        const now = typed.trim();
        if (base.locked.has(key) || typed === was || now === was) return [];
        const pointer = cellPointer(name, column);
        return [now === '' ? { pointer, op: 'remove' } : { pointer, op: 'set', value: now }];
      }),
    );
}

/** A new environment as one list item: its ID and the vars it sets. */
function added(draft: EnvGrid, column: EnvColumn): PointerEdit {
  const vars = Object.fromEntries(
    draft.vars.flatMap((name) => {
      const value = (draft.cells[cellKey(name, column.key)] ?? '').trim();
      return value === '' ? [] : [[name, value]];
    }),
  );
  const value = Object.keys(vars).length > 0 ? { id: column.id, vars } : { id: column.id };
  return { pointer: '/profiles/-', op: 'insert', value };
}

/** The edits that turn the config `base` was read from into `draft`: renames, cells, new environments. */
export function gridEdits(base: EnvGrid, draft: EnvGrid): PointerEdit[] {
  const renames = draft.columns.flatMap((column): PointerEdit[] => {
    const was = base.columns.find((c) => c.key === column.key);
    if (column.at === undefined || !was || was.id === column.id) return [];
    return [{ pointer: `/profiles/${column.at}/id`, op: 'set', value: column.id }];
  });
  const fresh = draft.columns.filter((c) => c.key !== BASE && c.at === undefined);
  return [...renames, ...cellEdits(base, draft), ...fresh.map((c) => added(draft, c))];
}
