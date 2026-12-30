import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { SCRIPT } from './answer.js';

/** The SDK's folder in the root's `node_modules`, watched so an install is picked up (D1869). */
const SDK_DIR = 'node_modules/@v007m/vibranium-sdk';

/** Folders whose changes never touch a check, at any depth. */
const IGNORED = new Set(['node_modules', '.git', '.vibranium']);

/** Build and test output folders at the root, which tools rewrite on their own. */
const OUTPUT = new Set(['dist', 'build', 'coverage', 'out', '.next', 'target']);

/**
 * Whether a change to `project` (a path under the root, `/`-separated) can change what a check
 * finds, besides an edit tsserver reports (D1872): an api, test or config YAML file, the env
 * schema, a code file the editor does not hold open, or the SDK being installed.
 */
export function stales(project: string, open: boolean): boolean {
  if (project === '' || project.startsWith('../')) return false;
  if (SDK_DIR === project || SDK_DIR.startsWith(`${project}/`) || project.startsWith(`${SDK_DIR}/`))
    return true;
  const parts = project.split('/');
  if (OUTPUT.has(parts[0] ?? '') || parts.some((part) => IGNORED.has(part))) return false;
  const name = (parts.at(-1) ?? '').toLowerCase();
  if (name.endsWith('.yaml') || name.endsWith('.yml') || name === '.env.schema') return true;
  return !open && SCRIPT.test(name) && !name.endsWith('.d.ts');
}

/** A file's content as a hash, or why it cannot be read (gone, a folder). */
function hashOf(file: string): string {
  try {
    return createHash('sha256').update(readFileSync(file)).digest('hex');
  } catch (error) {
    return (error as NodeJS.ErrnoException).code ?? 'unreadable';
  }
}

/**
 * Which on-disk changes start a check, so a check never sets off the next (D1872): a change while
 * a check runs or in the quiet window after it is taken as the check's own (a module writing a
 * fixture as it loads), and any other change counts only when the file's content differs from
 * the last change seen to it.
 */
export class ChangeGate {
  readonly #quietMs: number;
  readonly #hashes = new Map<string, string>();
  #checking = false;
  #quietUntil = 0;

  constructor(quietMs: number) {
    this.#quietMs = quietMs;
  }

  started(): void {
    this.#checking = true;
  }

  ended(): void {
    this.#checking = false;
    this.#quietUntil = Date.now() + this.#quietMs;
  }

  /** Whether a change to `file` calls for a check. */
  passes(file: string): boolean {
    const hash = hashOf(file);
    const same = this.#hashes.get(file) === hash;
    this.#hashes.set(file, hash);
    return !same && !this.#checking && Date.now() >= this.#quietUntil;
  }
}
