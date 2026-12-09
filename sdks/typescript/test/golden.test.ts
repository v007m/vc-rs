import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { parse } from 'yaml';
import {
  type FileBuilder,
  api,
  apiFile,
  body,
  call,
  cel,
  command,
  emitYaml,
  example,
  fake,
  response,
  status,
  test,
  testFile,
  timing,
  v,
} from '../src/index.js';

const EXAMPLES = fileURLToPath(new URL('../../../site/src/examples/', import.meta.url));
const read = (path: string): string => readFileSync(`${EXAMPLES}${path}`, 'utf8');
const emit = (file: FileBuilder): string => emitYaml(file.build().tree);

const usersApi = apiFile('Users service')
  .baseUrl(`${v('usersUrl')}`)
  .apis(
    api('list', 'List users').path('/users'),
    api('create', 'Create a user')
      .post('/users')
      .vars({ name: fake.person.fullName(), email: fake.internet.email() })
      .body({ name: v('name'), email: v('email') })
      .expect(status(201))
      .save({ userId: response('body.id') })
      .cleanup('delete', { userId: response('body.id') }),
    api('get', 'Get a user').get(`/users/${v('userId')}`),
    api('delete', 'Delete a user')
      .delete(`/users/${v('userId')}`)
      .expect(status(204, 404)),
  );

const crud = testFile('User accounts')
  .tags('users', 'smoke')
  .beforeAll(command('vc demo start --port 7421 --detach'))
  .afterAll(command('vc demo stop --port 7421'))
  .tests(
    test('listsUsers', 'Lists users').call('users#list').expect(status(200)),
    test('createsUser', 'Creates a user with the given email')
      .call('users#create')
      .vars({ email: 'ada@example.com' })
      .expect(body('email').equals('ada@example.com'), body('id').type('string')),
    test('getsCreatedUser', 'Returns the user that was just created')
      .before(call('users#create'))
      .call('users#get')
      .expect(status(200), body('id').equals(v('userId')), timing('total').lt('500ms')),
    test('rejectsMissingEmail', 'Rejects a user without an email')
      .call('users#create')
      .body({ name: 'No Email' })
      .expect(status(400)),
  );

const polling = testFile('Waiting for a user')
  .tags('users')
  .tests(
    test('waitsForNewUser', 'Polls until the new user can be read')
      .before(call('users#create'))
      .call('users#get')
      .poll({
        until: [status(200), body('id').equals(v('userId'))],
        every: '500ms',
        timeout: '10s',
      })
      .expect(status(200)),
  );

const signup = testFile('Sign-up rules')
  .tags('users')
  .tests(
    test('createsUsersFromRows', 'Creates a user for each row')
      .examples([
        { name: 'Ada Lovelace', email: 'ada@example.com' },
        { name: 'Grace Hopper', email: 'grace@example.com' },
        { name: 'Alan Turing', email: 'alan@example.com' },
      ])
      .call('users#create')
      .expect(body('name').equals(example('name')), body('email').equals(example('email'))),
    test('rejectsBadBodies', 'Rejects bodies without a valid email')
      .examples([{ body: { name: 'No Email' } }, { body: { name: 'Number Email', email: 42 } }])
      .call('users#create')
      .body(example('body'))
      .expect(status(400), body('error').contains('email')),
  );

const echoApi = apiFile('Echo service')
  .baseUrl(`${v('echoUrl')}`)
  .apis(
    api('search', 'Search, echoed back')
      .path('/echo')
      .query({ q: v('term'), limit: v('limit') })
      .vars({ limit: 10 })
      .expect(status(200)),
    api('whoAmI', 'Show the request headers').path('/echo').auth('demoLogin'),
  );

const search = testFile('Search')
  .tags('search')
  .tests(
    test('echoesSearchTerm', 'Sends each term as a query parameter')
      .examples([
        { term: 'shoes', limit: 5 },
        { term: 'red hats', limit: 20 },
      ])
      .call('echo#search')
      .expect(body('query').equals({ q: example('term'), limit: example('limit').pipe('string') })),
  );

const auth = testFile('Auth flow')
  .tags('auth')
  .tests(
    test('sendsBearerToken', 'Sends the token the login flow saved')
      .call('echo#whoAmI')
      .expect(
        status(200),
        cel(
          'sends the bearer token',
          "response.body.headers.authorization == 'Bearer token-for-ada'",
        ),
      ),
    test('logsInAsAnotherUser', 'Uses the same flow with other vars')
      .call('echo#whoAmI')
      .auth('demoLogin', { username: 'grace' })
      .expect(
        cel('logs in as grace', "response.body.headers.authorization == 'Bearer token-for-grace'"),
      ),
  );

describe('builders write the site examples as written', () => {
  it.each([
    ['services/users/users.api.yaml', usersApi],
    ['services/users/crud.test.yaml', crud],
    ['services/users/polling.test.yaml', polling],
    ['services/echo/echo.api.yaml', echoApi],
    ['services/echo/search.test.yaml', search],
    ['services/echo/auth.test.yaml', auth],
  ] as const)('%s, byte for byte', (path, file) => {
    expect(emit(file)).toBe(read(path));
  });

  it('services/users/signup.test.yaml, as the same tree (its rows are flow maps)', () => {
    const text = emit(signup);
    expect(parse(text)).toEqual(parse(read('services/users/signup.test.yaml')));
    expect(text).toContain('\n\n  - id: rejectsBadBodies\n');
  });
});
