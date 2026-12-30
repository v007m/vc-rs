import { SCRIPT } from './answer.js';

/** The SDK's folder in the root's `node_modules`, watched so an install is picked up (D1869). */
const SDK_DIR = 'node_modules/@v007m/vibranium-sdk';

/** Folders whose changes never touch a check. */
const IGNORED = new Set(['node_modules', '.git', '.vibranium']);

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
  if (parts.some((part) => IGNORED.has(part))) return false;
  const name = (parts.at(-1) ?? '').toLowerCase();
  if (name.endsWith('.yaml') || name.endsWith('.yml') || name === '.env.schema') return true;
  return !open && SCRIPT.test(name) && !name.endsWith('.d.ts');
}
