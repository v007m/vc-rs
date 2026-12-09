import { Document, isMap, isPair, isScalar, isSeq, visit } from 'yaml';
import { type Plain } from '../builders/node.js';

/** The top-level keys a blank line sets apart, as `vc init` and the docs write them. */
const SECTIONS = new Set(['tests', 'apis']);
const LIFECYCLE = new Set([
  'beforeAll',
  'afterAll',
  'beforeEach',
  'afterEach',
  'beforeRun',
  'afterRun',
]);

/** Lists of plain values on one line: `tags: [users, smoke]`, `status: [204, 404]`. */
function flowScalarLists(doc: Document): void {
  visit(doc, {
    Seq(_, seq) {
      if (seq.items.length > 0 && seq.items.every((item) => isScalar(item))) seq.flow = true;
    },
  });
}

/** Blank lines before `tests` and `apis`, between their items, and before the lifecycle blocks. */
function spaceSections(doc: Document): void {
  if (!isMap(doc.contents)) return;
  let previous = '';
  for (const pair of doc.contents.items) {
    if (!isPair(pair) || !isScalar(pair.key)) continue;
    const key = String(pair.key.value);
    const opensLifecycle = LIFECYCLE.has(key) && !LIFECYCLE.has(previous);
    if (previous !== '' && (SECTIONS.has(key) || opensLifecycle)) pair.key.spaceBefore = true;
    if (SECTIONS.has(key) && isSeq(pair.value)) {
      pair.value.items.forEach((item, index) => {
        if (index > 0 && isMap(item)) item.spaceBefore = true;
      });
    }
    previous = key;
  }
}

/** A definition file's YAML text in the house style. */
export function emitYaml(tree: Plain): string {
  const doc = new Document(tree, { version: '1.2' });
  flowScalarLists(doc);
  spaceSections(doc);
  return doc.toString({ lineWidth: 0, indentSeq: true, flowCollectionPadding: false });
}
