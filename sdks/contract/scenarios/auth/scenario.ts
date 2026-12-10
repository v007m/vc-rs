import { cel, status, test, testFile } from '@v007m/vibranium-sdk';

export default [
  [
    testFile('Auth flow')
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
            cel(
              'logs in as grace',
              "response.body.headers.authorization == 'Bearer token-for-grace'",
            ),
          ),
      ),
    'services/echo/auth.vc.ts',
  ],
] as const;
