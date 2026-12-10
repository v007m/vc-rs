// The contract suite's TypeScript side (D339): runs one scenario's code tests through the SDK.
// Usage: node sdks/contract/ts/run.mjs <scenarioDir> <projectRoot> <outDir>
// scenarioDir/scenario.ts exports [FileBuilder, source path] pairs as its default; Node strips
// its types. Each pair is added to a project at projectRoot, whose own YAML (config and apis)
// the run uses, and the run's ctrf.json lands in outDir. The run is recorded, as an unrecorded run
// writes no report files (D670). vc writes reports only inside the
// project (V5132), so an outDir outside it is filled from .vibranium/contract/ts. Exits 0 once the
// run returns, whatever its status; non-zero only when the SDK throws. VIBRANIUM_BIN names the vc.
import { cpSync } from 'node:fs';
import { isAbsolute, relative, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { project } from '@v007m/vibranium-sdk';

const [scenarioDir, root, out] = process.argv.slice(2);
if (!scenarioDir || !root || !out) {
  console.error('usage: node run.mjs <scenarioDir> <projectRoot> <outDir>');
  process.exit(2);
}

const scenario = pathToFileURL(resolve(scenarioDir, 'scenario.ts')).href;
const { default: files } = await import(scenario);
const base = resolve(root);
const inside = relative(base, resolve(out));
const outside = inside.startsWith('..') || isAbsolute(inside);
const folder = outside ? '.vibranium/contract/ts' : inside;
await using p = project({ root: base });
for (const [builder, source] of files) p.add(builder, source);
const result = await p.run({ reports: ['ctrf'], out: folder });
if (outside) cpSync(resolve(base, folder), resolve(out), { recursive: true });
console.log(`${result.status}: ${files.length} files`);
