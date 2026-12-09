// Readies the npm packages for a release: sets the SDK's version and each platform package's to
// the one given, and lists the platform packages as the SDK's optionalDependencies at that version
// (D1082). The release workflow runs it, then copies each `vc` into npm/<package>/bin/ and
// publishes. The workspace never installs the platform packages: they exist only once released.
// Usage: node scripts/release-prep.mjs <version>
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const version = process.argv[2];
if (!version || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version)) {
  console.error('usage: node scripts/release-prep.mjs <semver version>');
  process.exit(2);
}

const read = (path) => JSON.parse(readFileSync(path, 'utf8'));
const write = (path, value) => writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);

const optional = {};
for (const dir of readdirSync('npm').sort()) {
  const path = join('npm', dir, 'package.json');
  const pkg = read(path);
  write(path, { ...pkg, version });
  optional[pkg.name] = version;
}
const sdk = read('package.json');
write('package.json', { ...sdk, version, optionalDependencies: optional });
console.log(
  `@v007m/vibranium-sdk ${version} with ${Object.keys(optional).length} platform packages`,
);
