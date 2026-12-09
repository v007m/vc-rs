import { readFileSync } from 'node:fs';
import { type FileBuilder, emitYaml } from '../src/index.js';

/** The 1-based line of the one line in `file` that holds `marker`. */
export function lineOf(file: string, marker: string): number {
  const lines = readFileSync(file, 'utf8').split('\n');
  const found = lines.flatMap((text, index) => (text.includes(marker) ? [index + 1] : []));
  if (found.length !== 1) throw new Error(`${marker} is on ${found.length} lines of ${file}`);
  return found[0] as number;
}

export const emit = (file: FileBuilder): string => emitYaml(file.build().tree);
