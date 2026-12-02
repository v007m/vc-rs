// Turns every ```yaml code block into a YAML | JSON tab pair (D18: the two formats are
// equivalent). The JSON is generated from the YAML at build time, so the two cannot drift.
//
// A block stays YAML-only when its meta holds `nojson`, or its title names a file that is not
// one of vc's four kinds (GitHub Actions, OpenAPI, a plugin manifest), when it holds a line of just `...` (lines left out), or when it is not
// one YAML document that maps to JSON.
//
// Conversion: YAML 1.2 core schema (`yes` is a string), comments are dropped, aliases and merge
// keys are expanded, numbers go through JS doubles (`1.0` is `1`).
import { parseDocument } from 'yaml';

const OPT_OUT = 'nojson';
const IMPORT = "import { Tabs, TabItem } from '@astrojs/starlight/components';";
const COMPONENTS = ['Tabs', 'TabItem'];

/** `text` with the indent every non-blank line shares removed, as an excerpt of a nested list has. */
function dedent(text) {
  const lines = text.split('\n').filter((line) => line.trim() !== '');
  const indent = Math.min(...lines.map((line) => line.length - line.trimStart().length));
  return indent > 0 && Number.isFinite(indent) ? text.split('\n').map((line) => line.slice(indent)).join('\n') : text;
}

/** The JSON text of `yaml`, or null when the block should stay YAML-only. */
export function toJson(block) {
  const yaml = dedent(block);
  if (yaml.split('\n').some((line) => line.trim() === '...')) return null;
  const doc = parseDocument(yaml, { prettyErrors: false });
  if (doc.errors.length > 0 || doc.warnings.length > 0 || doc.contents === null) return null;
  const value = doc.toJS();
  return value !== null && typeof value === 'object' ? JSON.stringify(value, null, 2) : null;
}

/** `meta` with a `.yaml` or `.yml` file name in its title turned into `.json`; only the title is kept. */
export function jsonMeta(meta) {
  const title = /title=("[^"]*"|'[^']*')/.exec(meta ?? '');
  return title ? title[0].replace(/\.ya?ml\b/g, '.json') : null;
}

const attribute = (name, value) => ({ type: 'mdxJsxAttribute', name, value });
const element = (name, attributes, children) => ({
  type: 'mdxJsxFlowElement',
  name,
  attributes,
  children,
});
const tab = (label, code) => element('TabItem', [attribute('label', label)], [code]);

function tabs(node, json) {
  const code = { type: 'code', lang: 'json', meta: jsonMeta(node.meta), value: json };
  return element('Tabs', [attribute('syncKey', 'format')], [tab('YAML', node), tab('JSON', code)]);
}

const VC_FILE = /(^|\/)vibranium\.config\.ya?ml|\.(api|test|load)\.ya?ml/;

function convertible(node) {
  const language = node.lang === 'yaml' || node.lang === 'yml';
  const meta = node.meta ?? '';
  const title = /title=(?:"([^"]*)"|'([^']*)')/.exec(meta);
  const foreign = title !== null && !VC_FILE.test(title[1] ?? title[2]);
  return language && !foreign && !meta.split(/\s+/).includes(OPT_OUT);
}

/** Replaces the convertible blocks under `parent` in place; the count of those it replaced. */
function walk(parent) {
  let count = 0;
  const inTabs = parent.type === 'mdxJsxFlowElement' && COMPONENTS.includes(parent.name);
  const children = parent.children ?? [];
  for (let at = 0; at < children.length; at += 1) {
    const node = children[at];
    const json = !inTabs && node.type === 'code' && convertible(node) ? toJson(node.value) : null;
    if (json === null) {
      count += walk(node);
    } else {
      children[at] = tabs(node, json);
      count += 1;
    }
  }
  return count;
}

const imported = (tree) =>
  tree.children.some((node) => node.type === 'mdxjsEsm' && COMPONENTS.every((name) => node.value.includes(name)));

const specifier = (name) => ({
  type: 'ImportSpecifier',
  imported: { type: 'Identifier', name },
  local: { type: 'Identifier', name },
});

function importNode() {
  const declaration = {
    type: 'ImportDeclaration',
    specifiers: COMPONENTS.map(specifier),
    source: { type: 'Literal', value: '@astrojs/starlight/components', raw: "'@astrojs/starlight/components'" },
    attributes: [],
  };
  return { type: 'mdxjsEsm', value: IMPORT, data: { estree: { type: 'Program', sourceType: 'module', body: [declaration] } } };
}

export default function remarkYamlJsonTabs() {
  return (tree) => {
    if (walk(tree) > 0 && !imported(tree)) tree.children.unshift(importNode());
  };
}
