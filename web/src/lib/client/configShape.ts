import { yamlLanguage } from '@codemirror/lang-yaml';

type Node = ReturnType<typeof yamlLanguage.parser.parse>['topNode'];

/**
 * A value New auth… does not read: an alias (`*base`), or a node of a kind it has no reader for.
 * It is never edited through, since what it stands for is not known (D1854).
 */
export class Unread {
  constructor(readonly what: string) {}
}

/** A YAML value as New auth… reads it: a map, a list, a scalar's text, null, or [`Unread`]. */
export type Shape = ReadonlyMap<string, Shape> | readonly Shape[] | string | null | Unread;

/** The plain scalars YAML reads as null, an empty value among them. */
const NULLS = new Set(['', '~', 'null', 'Null', 'NULL']);
/** The tokens around a value that are not the value, a document's `---`, `...` and directives among them. */
const MARKS = new Set([
  ...[':', '?', '-', '{', '}', '[', ']', ',', 'Comment', 'Key', 'Anchor', 'Tag'],
  ...['DirectiveEnd', 'DocEnd', 'Directive'],
]);

/** Marks a list read from a flow sequence (`[a, b]`): the engine adds an item to none but an empty one. */
const FLOW = Symbol('flow');

/** Whether `shape` is a list written as flow, `[…]`. */
export function isFlow(shape: Shape | undefined): shape is readonly Shape[] {
  return Array.isArray(shape) && FLOW in shape;
}

/** A quoted scalar's text: `'it''s'` is `it's`, `"a\"b"` is `a"b`. */
function unquoted(written: string): string {
  if (written.startsWith("'")) return written.slice(1, -1).replaceAll("''", "'");
  try {
    return String(JSON.parse(written));
  } catch {
    return written.slice(1, -1);
  }
}

/** The node's children that hold a value, its marks and comments left out. */
function values(node: Node): Node[] {
  const found: Node[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling)
    if (!MARKS.has(child.name)) found.push(child);
  return found;
}

type Reader = (node: Node, text: string) => Shape;

const READERS: Readonly<Record<string, Reader>> = {
  BlockMapping: mapOf,
  FlowMapping: mapOf,
  BlockSequence: listOf,
  FlowSequence: (node, text) => {
    const list = listOf(node, text);
    Object.defineProperty(list, FLOW, { value: true });
    return list;
  },
  Literal: (node, text) => {
    const plain = text.slice(node.from, node.to).trim();
    return NULLS.has(plain) ? null : plain;
  },
  QuotedLiteral: (node, text) => unquoted(text.slice(node.from, node.to)),
  BlockLiteral: (node, text) => text.slice(node.from, node.to),
  Anchored: (node, text) => valueOf(values(node).at(-1), text),
  Tagged: (node, text) => valueOf(values(node).at(-1), text),
  Item: (node, text) => valueOf(values(node)[0], text),
};

/** What `node` holds: null when there is none; an alias, or a kind it cannot read, is unread. */
function valueOf(node: Node | undefined, text: string): Shape {
  if (!node) return null;
  const reader = READERS[node.name];
  if (reader) return reader(node, text);
  return new Unread(node.name === 'Alias' ? 'an alias' : 'written in a way New auth… cannot read');
}

function mapOf(node: Node, text: string): Shape {
  const map = new Map<string, Shape>();
  for (const pair of node.getChildren('Pair')) {
    const key = valueOf(pair.getChild('Key')?.firstChild ?? undefined, text);
    if (typeof key === 'string') map.set(key, valueOf(values(pair)[0], text));
  }
  return map;
}

function listOf(node: Node, text: string): Shape[] {
  return node.getChildren('Item').map((item) => valueOf(item, text));
}

/** `text` as a YAML document's shape; undefined when it does not parse. */
export function parseShape(text: string): Shape | undefined {
  const tree = yamlLanguage.parser.parse(text);
  let broken = false;
  tree.iterate({
    enter: (node) => {
      if (node.type.isError) broken = true;
    },
  });
  if (broken) return undefined;
  return valueOf(values(tree.topNode.getChild('Document') ?? tree.topNode)[0], text);
}

/** Every `id` the document sets as text, at any depth: a file's IDs are unique (V2001). */
export function idsOf(shape: Shape): Set<string> {
  const found = new Set<string>();
  const visit = (value: Shape): void => {
    if (Array.isArray(value)) value.forEach(visit);
    if (!(value instanceof Map)) return;
    for (const [key, inner] of value) {
      if (key === 'id' && typeof inner === 'string') found.add(inner);
      visit(inner);
    }
  };
  visit(shape);
  return found;
}
