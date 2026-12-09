import { readFileSync } from 'node:fs';
import { parse } from 'yaml';
import { ApiFileBuilder, TestFileBuilder } from './files.js';
import { type Field, type Plain } from './node.js';
import { captureSite } from './site.js';

const KIND = /\.(test|api)\.ya?ml$/;

/**
 * A file builder that starts from a definition file as written; later calls add to it or replace
 * its keys. The kind comes from the suffix (`.test.yaml` or `.api.yaml`).
 */
export function fromYaml(path: `${string}.test.${'yaml' | 'yml'}`): TestFileBuilder;
export function fromYaml(path: `${string}.api.${'yaml' | 'yml'}`): ApiFileBuilder;
export function fromYaml(path: string): TestFileBuilder | ApiFileBuilder;
export function fromYaml(path: string): TestFileBuilder | ApiFileBuilder {
  const kind = KIND.exec(path)?.[1];
  if (kind === undefined) {
    throw new Error(
      `${path} is not a definition file: its name must end in .test.yaml or .api.yaml`,
    );
  }
  const tree = parse(readFileSync(path, 'utf8'), { version: '1.2' }) as Plain;
  if (typeof tree !== 'object' || tree === null || Array.isArray(tree)) {
    throw new Error(`${path} does not hold a map of keys`);
  }
  const site = captureSite();
  const fields: Field[] = Object.entries(tree).map(([key, value]) => ({ key, value, site }));
  return kind === 'test' ? new TestFileBuilder(fields, site) : new ApiFileBuilder(fields, site);
}
