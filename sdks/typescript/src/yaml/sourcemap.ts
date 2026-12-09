import {
  LineCounter,
  type Node as YamlNode,
  isMap,
  isPair,
  isScalar,
  isSeq,
  parseDocument,
} from 'yaml';
import { type NodePath, type SiteMap } from '../builders/node.js';
import { type CallSite } from '../builders/site.js';

/** The deepest node path whose source range holds `offset`. */
function pathAt(node: unknown, offset: number, path: (string | number)[]): (string | number)[] {
  if (isMap(node)) {
    for (const pair of node.items) {
      if (!isPair(pair)) continue;
      const key = isScalar(pair.key) ? String(pair.key.value) : undefined;
      if (key === undefined) continue;
      const keyRange = (pair.key as YamlNode).range;
      const valueRange = (pair.value as YamlNode | null)?.range;
      const start = keyRange?.[0] ?? Infinity;
      const end = valueRange?.[2] ?? keyRange?.[2] ?? -1;
      if (offset >= start && offset <= end) return pathAt(pair.value, offset, [...path, key]);
    }
  }
  if (isSeq(node)) {
    for (const [index, item] of node.items.entries()) {
      const range = (item as YamlNode | null)?.range;
      if (range && offset >= range[0] && offset <= range[2]) {
        return pathAt(item, offset, [...path, index]);
      }
    }
  }
  return path;
}

/**
 * The UTF-16 index of a 1-based column on the line starting at `lineStart`. The engine counts
 * columns in characters (Unicode scalar values), so an emoji is one column but two UTF-16 units.
 */
function utf16Offset(text: string, lineStart: number, column: number): number {
  let offset = lineStart;
  for (let left = column - 1; left > 0 && offset < text.length; left -= 1) {
    if (text[offset] === '\n') break;
    offset += (text.codePointAt(offset) ?? 0) > 0xffff ? 2 : 1;
  }
  return offset;
}

/** Maps a line and column of emitted YAML back to the builder call that wrote that node. */
export class SourceMap {
  readonly #text: string;
  readonly #sites: SiteMap;
  #doc: ReturnType<typeof parseDocument> | undefined;
  #lines: LineCounter | undefined;

  constructor(text: string, sites: SiteMap) {
    this.#text = text;
    this.#sites = sites;
  }

  /** The node path at a 1-based line and column, the column counted in characters as the engine counts it. */
  pathAt(line: number, column: number): NodePath {
    if (!this.#doc || !this.#lines) {
      this.#lines = new LineCounter();
      this.#doc = parseDocument(this.#text, { lineCounter: this.#lines, keepSourceTokens: false });
    }
    const starts = this.#lines.lineStarts;
    const lineStart = starts[Math.max(0, Math.min(line - 1, starts.length - 1))] ?? 0;
    return pathAt(this.#doc.contents, utf16Offset(this.#text, lineStart, column), []);
  }

  /** The call site of the node at a line and column, or of its nearest recorded ancestor. */
  siteAt(line: number, column: number): CallSite | undefined {
    return this.#sites.nearest(this.pathAt(line, column));
  }
}
