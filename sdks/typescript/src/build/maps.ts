import { resolve } from 'node:path';
import { parse } from 'yaml';
import { type NodePath, type Plain, type SiteMap } from '../builders/node.js';
import { type CallSite } from '../builders/site.js';
import { SourceMap } from '../yaml/sourcemap.js';

/** `<file>.map.json` beside a built file (D1081): YAML lines to source lines, 1-based. */
export interface LineMap {
  readonly version: 1;
  /** The code module, as a project path. */
  readonly source: string;
  /** `[yamlLine, sourceLine, sourceColumn]`, sorted by `yamlLine`, one where the source changes. */
  readonly lines: readonly (readonly [number, number, number])[];
}

/** What a built file's map is made from: the module, and the tree `add()` built from it. */
export interface MapSource {
  readonly from: string;
  readonly tree: Plain;
  readonly sites: SiteMap;
}

type TestList = { readonly tests?: readonly { readonly id?: unknown }[] } | null;

/** The `id` of each test in a tree, in order. */
function testIds(tree: unknown): unknown[] {
  return ((tree as TestList)?.tests ?? []).map((test) => test?.id);
}

/** The first column of a line's content, past its indent and any `- ` list marks. */
function contentColumn(line: string): number {
  return (/^\s*(?:-\s+)*/.exec(line)?.[0].length ?? 0) + 1;
}

/**
 * The line map of `text`, a file as the export wrote it. The export may have cut tests that only
 * the test runner can run (D1075), so a test is matched to the built tree by its `id`. Only
 * sites in the module itself are kept: a node a helper module built maps to its nearest ancestor
 * the module wrote.
 */
export function lineMap(root: string, text: string, source: MapSource): LineMap {
  const module = resolve(root, source.from);
  const original = new Map(testIds(source.tree).map((id, index) => [id, index]));
  const positions = testIds(parse(text)).map((id) => original.get(id));
  const map = new SourceMap(text, source.sites);
  const siteOf = (path: NodePath): CallSite | undefined => {
    const index = path[0] === 'tests' && typeof path[1] === 'number' ? positions[path[1]] : -1;
    const real = index === undefined || index < 0 ? path : ['tests', index, ...path.slice(2)];
    for (let end = real.length; end >= 0; end -= 1) {
      const site = source.sites.get(real.slice(0, end));
      if (site?.file === module) return site;
    }
    return undefined;
  };
  const lines: [number, number, number][] = [];
  text.split('\n').forEach((line, index) => {
    if (line.trim() === '' || line.trimStart().startsWith('#')) return;
    const site = siteOf(map.pathAt(index + 1, contentColumn(line)));
    const last = lines.at(-1);
    if (!site || (last && last[1] === site.line && last[2] === site.column)) return;
    lines.push([index + 1, site.line, site.column]);
  });
  return { version: 1, source: source.from, lines };
}
