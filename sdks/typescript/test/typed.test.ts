import { fileURLToPath } from 'node:url';
import { describe, expect, expectTypeOf, it } from 'vitest';
import {
  type BodyPath,
  TypedCall,
  body,
  fake,
  call,
  custom,
  fn,
  test,
  testFile,
  typedApi,
  v,
} from '../src/index.js';
import { hook, users } from './fixtures/typed/vc.gen.js';
import { emit, lineOf } from './helpers.js';

const HERE = fileURLToPath(import.meta.url);

describe('the generated api functions', () => {
  it('write the same call as call(…), with the api ID from vc.gen.ts', () => {
    const file = testFile('Users').tests(
      test('createsUser').steps(
        users.createUser({ email: fake.email() }).save({ userId: body('$.id') }),
        users.getUser({ userId: v('userId') }).expect(body('$.email').type('string')),
        users.listUsers(),
      ),
    );
    expect(emit(file)).toBe(
      [
        'name: Users',
        '',
        'tests:',
        '  - id: createsUser',
        '    steps:',
        '      - call: users#createUser',
        '        vars:',
        '          email: ${fake.internet.email}',
        '        save:',
        '          userId: ${response.body.id}',
        '      - call: users#getUser',
        '        vars:',
        '          userId: ${var.userId}',
        '        expect:',
        '          body:',
        '            match:',
        '              email:',
        '                $type: string',
        '      - call: users#listUsers',
        '',
      ].join('\n'),
    );
  });

  it('are TypedCall actions with their id, and record the caller as the site', () => {
    const made = users.getUser({ userId: '1' }); // site: typed-call
    expect(made).toBeInstanceOf(TypedCall);
    expect(users.getUser.id).toBe('users#getUser');
    expect(made.site).toMatchObject({ file: HERE, line: lineOf(HERE, '// site: ' + 'typed-call') });
  });

  it('type vars and response paths as vc sdk generate declared them', () => {
    expectTypeOf(users.createUser).parameter(0).toEqualTypeOf<{
      readonly email: string | import('../src/index.js').Template | BodyPath;
      readonly name?: string | import('../src/index.js').Template | BodyPath;
    }>();
    // @ts-expect-error email is required
    users.createUser({});
    // @ts-expect-error userId is a string
    users.getUser({ userId: 1 });
    // @ts-expect-error no var is named nope
    users.getUser({ userId: '1', nope: 2 });
    // @ts-expect-error the response has no $.missing
    users.createUser({ email: 'a' }).save({ x: body('$.missing') });
    users.createUser({ email: 'a' }).save({ id: body('id'), tag: body('$.tags[0]') });
    // Untyped paths stay open when vc.gen.ts gives no Paths.
    users.listUsers({ limit: 5 }).save({ any: body('$.whatever') });
    expectTypeOf(typedApi('a#b')).returns.toEqualTypeOf<TypedCall>();
  });
});

describe('the generated hook names', () => {
  it('give the /hooks/<file>#<export> reference each name stands for', () => {
    expect(hook('checkTotal')).toBe('/hooks/checks.ts#checkTotal');
    expect(hook('auth.sign')).toBe('/hooks/auth.ts#sign');
    expectTypeOf(hook('seedProducts')).toEqualTypeOf<'/hooks/seed.ts#seedProducts'>();
    // @ts-expect-error only generated names are allowed
    expect(() => hook('nope')).toThrow(/no hook is named nope/);
  });

  it('fit wherever a function reference goes', () => {
    const file = testFile('Orders').tests(
      test('checksTotals').steps(
        fn(hook('seedProducts')),
        call('orders#create').expect(custom(hook('checkTotal'))),
      ),
    );
    expect(emit(file)).toContain('      - function: /hooks/seed.ts#seedProducts\n');
    expect(emit(file)).toContain('/hooks/checks.ts#checkTotal');
  });
});
