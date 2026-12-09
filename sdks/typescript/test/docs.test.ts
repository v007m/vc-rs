import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { describe, expect, it } from 'vitest';
import { FileBuilder, emitYaml } from '../src/index.js';

/**
 * The guides' code examples run: each `ts` block titled `….vc.ts` is imported as written, and the
 * file it exports must emit the `yaml` block that follows it.
 */

const GUIDES = fileURLToPath(new URL('../../../site/src/content/docs/guides/', import.meta.url));
const SDK = pathToFileURL(fileURLToPath(new URL('../src/index.ts', import.meta.url))).href;

interface Example {
  readonly title: string;
  readonly code: string;
  readonly yaml: string;
}

const BLOCK = /```(\w+)([^\n]*)\n([\s\S]*?)\n```/g;

/** The `.vc.ts` blocks of a guide, each with the `yaml` block after it. */
function examples(guide: string): Example[] {
  const text = readFileSync(join(GUIDES, guide), 'utf8');
  const blocks = [...text.matchAll(BLOCK)].map(([, lang, meta, body]) => ({
    lang: lang as string,
    title: /title="([^"]+)"/.exec(meta as string)?.[1] ?? '',
    body: body as string,
  }));
  return blocks.flatMap((block, index) => {
    const next = blocks[index + 1];
    if (block.lang !== 'ts' || !block.title.endsWith('.vc.ts')) return [];
    if (next?.lang !== 'yaml')
      throw new Error(`${guide}: ${block.title} has no yaml block after it`);
    return [{ title: block.title, code: block.body, yaml: `${next.body}\n` }];
  });
}

const scratch = mkdtempSync(join(tmpdir(), 'vc-docs-'));

async function load(example: Example): Promise<FileBuilder[]> {
  const path = join(scratch, example.title);
  mkdirSync(join(path, '..'), { recursive: true });
  writeFileSync(path, example.code.replaceAll("'@v007m/vibranium-sdk'", `'${SDK}'`));
  const module = (await import(pathToFileURL(path).href)) as Record<string, unknown>;
  return Object.values(module).filter((value) => value instanceof FileBuilder);
}

describe.each(['typescript-sdk.mdx'])('the examples of %s', (guide) => {
  const found = examples(guide);

  it('has examples', () => {
    expect(found.length).toBeGreaterThan(0);
  });

  it.each(found.map((example) => [example.title, example]))(
    '%s writes the yaml shown after it',
    async (_, example) => {
      const files = await load(example);
      expect(files).toHaveLength(1);
      expect(emitYaml((files[0] as FileBuilder).build().tree)).toBe(example.yaml);
    },
  );
});
