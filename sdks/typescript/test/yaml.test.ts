import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import {
  ApiFileBuilder,
  TestFileBuilder,
  apiFile,
  command,
  emitYaml,
  fileId,
  fromYaml,
  overlayPath,
  status,
  test,
  testFile,
} from '../src/index.js';
import { projectPath } from '../src/builders/paths.js';
import { SourceMap } from '../src/yaml/sourcemap.js';
import { emit, lineOf } from './helpers.js';

const HERE = fileURLToPath(import.meta.url);
const EXAMPLES = fileURLToPath(new URL('../../../site/src/examples/', import.meta.url));

describe('paths', () => {
  it('puts a code file under .vibranium/build/ts/ with its kind suffix', () => {
    expect(overlayPath('services/users/crud.vc.ts', 'test')).toBe(
      '.vibranium/build/ts/services/users/crud.test.yaml',
    );
    expect(overlayPath('services/users/users.vc.ts', 'api')).toBe(
      '.vibranium/build/ts/services/users/users.api.yaml',
    );
    expect(overlayPath('services/users/crud.ts', 'test')).toBe(
      '.vibranium/build/ts/services/users/crud.test.yaml',
    );
    expect(overlayPath('services/users/crud.vc.mjs', 'test')).toBe(
      '.vibranium/build/ts/services/users/crud.test.yaml',
    );
    expect(overlayPath('services/users/crud.vc.mts', 'test')).toBe(
      '.vibranium/build/ts/services/users/crud.test.yaml',
    );
  });

  it('puts a load file under .vibranium/build/ts/ with the load suffix and its load/ file ID', () => {
    const path = overlayPath('load/checkout/peak.vc.ts', 'load');
    expect(path).toBe('.vibranium/build/ts/load/checkout/peak.load.yaml');
    expect(fileId(path, 'load')).toBe('checkout.peak');
  });

  it('drops a .test or .spec before the code suffix, so the file ID has no extra word', () => {
    for (const source of [
      'services/users/crud.test.ts',
      'services/users/crud.spec.mts',
      'services/users/crud.test.vc.js',
      'services/users/crud.vc.test.ts',
      'services/users/crud.vc.spec.mjs',
    ]) {
      const path = overlayPath(source, 'test');
      expect(path).toBe('.vibranium/build/ts/services/users/crud.test.yaml');
      expect(fileId(path, 'test')).toBe('users.crud');
    }
    expect(overlayPath('services/users/users.spec.ts', 'api')).toBe(
      '.vibranium/build/ts/services/users/users.api.yaml',
    );
    expect(overlayPath('services/users/vc.test.ts', 'test')).toBe(
      '.vibranium/build/ts/services/users/vc.test.yaml',
    );
    expect(overlayPath('services/users/contest.ts', 'test')).toBe(
      '.vibranium/build/ts/services/users/contest.test.yaml',
    );
  });

  it('refuses a source path that is not a code module', () => {
    for (const source of ['services/users/crud.test.yaml', 'services/users/crud', 'crud.vc.py']) {
      expect(() => overlayPath(source, 'test')).toThrow(
        `${source} is not a code module (.ts, .js, .mts, …): give add() the path of the module that builds the file`,
      );
    }
  });

  it('names file IDs as the engine does (D139)', () => {
    expect(fileId('services/users/users.api.yaml', 'api')).toBe('users');
    expect(fileId('services/users/admin.api.yaml', 'api')).toBe('users.admin');
    expect(fileId('services/users/users.test.yaml', 'test')).toBe('users.users');
    expect(fileId('services/payments/refunds/partial.test.yaml', 'test')).toBe(
      'payments.refunds.partial',
    );
    expect(fileId('load/checkout.load.yaml', 'load')).toBe('checkout');
    expect(fileId('users.api.yaml', 'api')).toBe('users');
    expect(fileId('services/users/users.api.json', 'api')).toBe('users');
    expect(fileId('.vibranium/build/ts/services/users/crud.test.yaml', 'test')).toBe('users.crud');
    expect(fileId('.vibranium/build/py/services/users/users.api.yaml', 'api')).toBe('users');
    expect(fileId('.vibranium/build/ts/load/checkout.load.yaml', 'load')).toBe('checkout');
    expect(fileId('.vibranium/build/go/services/users/crud.test.yaml', 'test')).toBe(
      '.vibranium.build.go.services.users.crud',
    );
  });

  it('gives a code file the file ID of the YAML file it stands for', () => {
    const path = overlayPath('services/users/crud.vc.ts', 'test');
    expect(fileId(path, 'test')).toBe(fileId('services/users/crud.test.yaml', 'test'));
  });

  it('keeps paths inside the project', () => {
    expect(projectPath('/p', '/p/services/a.vc.ts')).toBe('services/a.vc.ts');
    expect(projectPath('/p', 'services/a.vc.ts')).toBe('services/a.vc.ts');
    expect(() => projectPath('/p', '/q/a.vc.ts')).toThrow(/not inside the project at \/p/);
    expect(() => projectPath('/p', '/p')).toThrow(/not inside/);
    expect(() => projectPath('/p', '../a.vc.ts')).toThrow(/not inside/);
  });

  it('normalizes a source path to one POSIX path relative to the project', () => {
    expect(projectPath('/p', './services/a.vc.ts')).toBe('services/a.vc.ts');
    expect(projectPath('/p', 'services/../services/a.vc.ts')).toBe('services/a.vc.ts');
    expect(projectPath('/p', 'services//users/./x.vc.ts')).toBe('services/users/x.vc.ts');
    expect(projectPath('/p', '/p/services/../services/a.vc.ts')).toBe('services/a.vc.ts');
    expect(projectPath('/p', '.\\services\\a.vc.ts')).toBe('services/a.vc.ts');
    expect(projectPath('/p', 'services\\users\\x.vc.ts')).toBe('services/users/x.vc.ts');
    expect(() => projectPath('/p', 'services/../../a.vc.ts')).toThrow(/not inside the project/);
    expect(() => projectPath('/p', '..\\a.vc.ts')).toThrow(/not inside the project/);
    expect(() => projectPath('/p', 'C:\\x.vc.ts')).toThrow(/not inside the project/);
    expect(() => projectPath('/p', '\\\\host\\share\\x.vc.ts')).toThrow(/not inside/);
    expect(() => projectPath('/p', '/p/services/..')).toThrow(/not inside/);
  });
});

describe('house style', () => {
  it('writes lists of plain values on one line and lists of maps as blocks', () => {
    expect(emitYaml({ tags: ['a', 'b'], status: [204, 404], rows: [{ a: 1 }] })).toBe(
      'tags: [a, b]\nstatus: [204, 404]\nrows:\n  - a: 1\n',
    );
  });

  it('sets apart tests, apis, their items and a run of lifecycle blocks', () => {
    const text = emit(
      testFile('F')
        .beforeAll(command('a'))
        .afterAll(command('b'))
        .tests(test('one').expect(status(200)), test('two')),
    );
    expect(text).toBe(
      [
        'name: F',
        '',
        'beforeAll:',
        '  - command: a',
        'afterAll:',
        '  - command: b',
        '',
        'tests:',
        '  - id: one',
        '    expect:',
        '      status: 200',
        '',
        '  - id: two',
        '',
      ].join('\n'),
    );
    expect(emit(apiFile().apis())).toBe('apis: []\n');
  });

  it('does not wrap long lines and quotes only what YAML 1.2 needs', () => {
    const long = 'x'.repeat(200);
    expect(emitYaml({ a: long, b: 'yes', c: '42', d: '${var.x}', e: 'a: b' })).toBe(
      `a: ${long}\nb: yes\nc: "42"\nd: \${var.x}\ne: "a: b"\n`,
    );
  });
});

describe('source map', () => {
  it('maps a line and column of the YAML back to the builder call', () => {
    const built = testFile('Map') // MAP:file
      .tests(
        test('one') // MAP:test
          .call('users#get') // MAP:call
          .expect(status(200)), // MAP:status
      )
      .build();
    const text = emitYaml(built.tree);
    const map = new SourceMap(text, built.sites);
    const lines = text.split('\n');
    const find = (needle: string): [number, number] => {
      const index = lines.findIndex((line) => line.includes(needle));
      return [index + 1, (lines[index] ?? '').indexOf(needle) + 1];
    };
    expect(map.pathAt(...find('call:'))).toEqual(['tests', 0, 'call']);
    expect(map.siteAt(...find('call:'))?.line).toBe(lineOf(HERE, 'MAP:' + 'call'));
    expect(map.siteAt(...find('users#get'))?.line).toBe(lineOf(HERE, 'MAP:' + 'call'));
    expect(map.siteAt(...find('200'))?.line).toBe(lineOf(HERE, 'MAP:' + 'status'));
    expect(map.siteAt(...find('id: one'))?.line).toBe(lineOf(HERE, 'MAP:' + 'test'));
    expect(map.siteAt(...find('name: Map'))?.line).toBe(lineOf(HERE, 'MAP:' + 'file'));
    expect(map.siteAt(999, 1)).toBeDefined();
  });

  it("counts the engine's columns in characters, as an é or an emoji before them shows", () => {
    const built = testFile('Wide')
      .tests(test('one').call('users#get').tags('é', '🎉🎉🎉', 'b'))
      .build();
    const text = emitYaml(built.tree);
    const map = new SourceMap(text, built.sites);
    const lines = text.split('\n');
    const index = lines.findIndex((line) => line.includes('🎉'));
    const line = lines[index] ?? '';
    const column = [...line.slice(0, line.lastIndexOf('b'))].length + 1;
    expect(line.lastIndexOf('b') + 1 - column).toBe(3);
    expect(map.pathAt(index + 1, column)).toEqual(['tests', 0, 'tags', 2]);
    const accent = [...line.slice(0, line.indexOf('🎉'))].length + 1;
    expect(map.pathAt(index + 1, accent)).toEqual(['tests', 0, 'tags', 1]);
  });
});

describe('fromYaml', () => {
  it('starts from a file as written and adds to it', () => {
    const file = fromYaml(`${EXAMPLES}services/users/crud.test.yaml`);
    expect(file).toBeInstanceOf(TestFileBuilder);
    const tree = file.tests(test('extra').call('users#list')).build().tree as {
      tests: { id: string }[];
    };
    expect(tree.tests.map((t) => t.id)).toEqual([
      'listsUsers',
      'createsUser',
      'getsCreatedUser',
      'rejectsMissingEmail',
      'extra',
    ]);
    expect(fromYaml(`${EXAMPLES}services/users/users.api.yaml`)).toBeInstanceOf(ApiFileBuilder);
  });

  it('writes an unchanged file back as it was', () => {
    for (const path of ['services/users/crud.test.yaml', 'services/echo/echo.api.yaml']) {
      expect(emit(fromYaml(`${EXAMPLES}${path}`))).toBe(readFileSync(`${EXAMPLES}${path}`, 'utf8'));
    }
  });

  it('refuses a file that is not a definition file or holds no map', () => {
    const dir = mkdtempSync(join(tmpdir(), 'vc-sdk-'));
    writeFileSync(join(dir, 'list.test.yaml'), '- a\n');
    expect(() => fromYaml(join(dir, 'vibranium.config.yaml'))).toThrow(/not a definition file/);
    expect(() => fromYaml(join(dir, 'list.test.yaml'))).toThrow(/does not hold a map/);
  });
});
