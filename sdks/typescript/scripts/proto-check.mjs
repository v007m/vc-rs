// Fails when src/gen is not what proto/ generates: regenerates into a temporary folder with the
// same template and compares the two trees file by file.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';

const files = (dir) =>
  readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(dir, join(entry.parentPath, entry.name)))
    .sort();

const out = mkdtempSync(join(tmpdir(), 'vc-sdk-proto-'));
try {
  execFileSync('buf', ['generate', '../../proto', '--template', 'buf.gen.yaml', '-o', out], {
    stdio: 'inherit',
  });
  const fresh = join(out, 'src/gen');
  const want = files(fresh);
  const have = files('src/gen');
  const stale = [
    ...want.filter((file) => !have.includes(file)).map((file) => `missing ${file}`),
    ...have.filter((file) => !want.includes(file)).map((file) => `extra ${file}`),
    ...want
      .filter((file) => have.includes(file))
      .filter(
        (file) => !readFileSync(join(fresh, file)).equals(readFileSync(join('src/gen', file))),
      )
      .map((file) => `changed ${file}`),
  ];
  if (stale.length > 0) {
    console.error(`src/gen is stale; run \`pnpm run proto\`:\n  ${stale.join('\n  ')}`);
    process.exitCode = 1;
  } else {
    console.log(`src/gen matches proto/ (${want.length} files)`);
  }
} finally {
  rmSync(out, { recursive: true, force: true });
}
