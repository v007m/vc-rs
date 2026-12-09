import { body, example, test, testFile } from '@v007m/vibranium-sdk';

export default [
  [
    testFile('Search')
      .tags('search')
      .tests(
        test('echoesSearchTerm', 'Sends each term as a query parameter')
          .examples([
            { term: 'shoes', limit: 5 },
            { term: 'red hats', limit: 20 },
          ])
          .call('echo#search')
          .expect(
            body('query').equals({ q: example('term'), limit: example('limit').pipe('string') }),
          ),
      ),
    'services/echo/search.vc.ts',
  ],
] as const;
