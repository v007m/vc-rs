# Vibranium syntax reference (for agents)

Short examples of the forms used most. Every block on this page is checked with `vc check` in Vibranium's own test suite, and they run against `vc demo` (the users service on port 7421). The full reference is at https://v007m.github.io/vc-rs/reference/syntax/ (`/vc-rs/llms-full.txt` has the whole site as text).

## Api file

```yaml title="vibranium.config.yaml"
syntaxVersion: 2
project: shop
vars:
  usersUrl: http://localhost:7421
profiles:
  - id: dev
    default: true
```

```yaml title="services/users/users.api.yaml"
name: Users service
baseUrl: ${var.usersUrl}

apis:
  - id: listUsers            # GET is the default method
    name: List users
    path: /users
    expect:
      status: 200

  - id: createUser
    name: Create a user
    method: POST
    path: /users
    vars:                    # defaults; a test or `vc call --var` overrides them
      name: ${fake.person.fullName}
      email: ${fake.internet.email}
    body:
      name: ${var.name}
      email: ${var.email}
    expect:
      status: 201
    save:                    # becomes ${var.userId} for what runs next in the test
      userId: ${response.body.id}
    cleanup:                 # runs after the test that created it
      call: deleteUser       # an api in the same file
      vars:
        userId: ${response.body.id}

  - id: tryCreateUser
    name: Try to create a user without an email, keeping the error
    method: POST
    path: /users
    body:
      name: ${fake.person.fullName}
    expect:
      status: [400, 422]     # a refusal either way, so nothing is created to clean up
    saveOn: 400              # save only from a 400 response
    save:
      problem: ${response.body.error}

  - id: getUser
    name: Get a user
    path: /users/${var.userId}
    timeout: 2s              # this request only; defaults.timeout covers the rest
    http:
      retry:                 # re-send after a connection error, a timeout, 502, 503 or 504
        max: 2               # further sends after the first; `http: {retry: 2}` is the short form

  - id: deleteUser
    name: Delete a user
    method: DELETE
    path: /users/${var.userId}
    expect:
      status: [204, 404]     # any of these

  - id: echo
    name: Echo a body
    method: POST
    path: /echo              # answers {method, path, query, headers, body}
    vars:
      tags: [a, b]
    body:
      ok: true
      tags: ${var.tags}
```

## Test file

```yaml title="services/users/crud.test.yaml"
name: User CRUD
tags: [users, smoke]         # every test in the file gets these

tests:
  - id: listsUsers
    name: Lists users
    call: users#listUsers
    expect:
      headers:
        content-type:
          $contains: application/json
      body:
        match:
          "[0].id":
            $type: string
          "[*].name":
            $every:
              $type: string

  - id: getsCreatedUser
    name: Returns the user that was just created
    before:                  # runs first; its `save` sets ${var.userId}
      - call: users#createUser
        vars:
          email: ada@example.com
    call: users#getUser
    expect:
      status: 200
      body:
        match:
          id: ${var.userId}
          email: ada@example.com
      timing:
        total:
          $lt: 500ms

  - id: rejectsBadEmail
    name: Rejects a user without an email
    examples:                # one instance per row: users.crud#rejectsBadEmail:1, :2
      - name: No Email
      - name: Also No Email
    call: users#createUser
    body:                    # replaces the api's body
      name: ${example.name}
    expect:
      status: 400            # replaces the api's `status: 201`

  - id: findsAdaByQuery
    name: Finds Ada by query
    call: users#listUsers
    query:
      name: Ada
    expect:
      status: 200

  - id: skipsForNow
    name: Skips for now
    skip: not ready yet      # shown as skipped; `vc run --include-skipped` runs it
    call: users#listUsers
```

## Matchers

A value in `body.match`, `headers` or `status` is either a literal (equality) or a map of matchers. Several matchers in one map must all hold.

```yaml title="services/users/matchers.test.yaml"
name: Matchers
tests:
  - id: echoesWhatItGets
    name: Echoes the body it gets
    call: users#echo
    expect:
      body:
        match:
          method: POST                    # a literal: equality
          body.ok: true                   # a dotted path into the JSON
          path: {$startsWith: /ec}
          body.tags: {$length: 2}
          "body.tags[0]": {$in: [a, b, c]}
          "body.tags[*]":
            $every:
              $type: string
          headers:
            $exists: true
          body.missing:
            $exists: false
      cel:
        echoes two tags: response.body.body.tags.size() == 2
```

| Matcher | Example |
| --- | --- |
| Literal, `$eq`, `$ne` | `id: "2"`, `status: {$ne: 500}` |
| `$type` | `{$type: string}` (`string`, `number`, `integer`, `boolean`, `array`, `object`, `null`) |
| `$exists`, `$empty` | `{$exists: false}`, `{$empty: false}` |
| `$contains`, `$startsWith`, `$endsWith`, `$regex`, `$format` | `{$regex: "^ord_\\d+$"}`, `{$format: email}` |
| `$in`, `$notIn` | `{$in: [pending, paid]}` |
| `$lt`, `$lte`, `$gt`, `$gte`, `$between` | `{$gte: 1}`, `{$between: [1, 10]}`, durations for `timing` (`{$lt: 500ms}`) |
| `$length` | `{$length: 2}`, `{$length: {$gte: 5}}` |
| `$every`, `$some`, `$none` | Over a list path such as `"[*].name"` |
| `$allOf`, `$anyOf`, `$not` | Combine other matchers |
| `body.equals` | The whole body, exactly |
| `body.size` | The body's size: `body: {size: {$lt: 10kb}}` (not a matcher inside `match`) |
| `body.schema` | A JSON Schema: `{$file: ../../schemas/user.json}` |
| `cel` | Named CEL expressions over `response`, `request` and `var` |
| `custom` | `- function: ../../hooks/checks.ts#name`, returning `true` or a message |

A map of plain keys is a literal object and must equal its field exactly. Do not nest a `$` matcher under a plain key inside it (V2217): under `body.match`, name the field by its path (`payment.amount: {$gt: 0}`). `body.equals` is data, so a `$` key there is a literal key.

A literal object must equal its field exactly; `expect: {body: {equals: …}}` does the same for the whole body. `equals` is not a matcher, so never put it under `match`; `size` is not one either:

```yaml title="services/users/equals.test.yaml"
name: Exact objects
tests:
  - id: echoesExactly
    name: Echoes exactly the body it gets
    call: users#echo
    vars:
      tags: []
    expect:
      body:
        size: {$lt: 10kb}
        match:
          body: {ok: true, tags: []}   # the echoed body, no more and no less
```

## Steps, saves and secrets

```dotenv title=".env.schema"
USERS_TOKEN=
```

```yaml title="services/users/flow.test.yaml"
name: User flows
tests:
  - id: createsThenReadsUser
    name: Creates a user, then reads it back
    defaults: {headers: {authorization: "Bearer ${secret.USERS_TOKEN}"}}
    steps:
      - id: create
        call: users#createUser
        vars:
          email: grace@example.com
      - id: read
        call: users#getUser
        vars:
          userId: ${step.create.body.id}   # a step's response, by step id
        expect:
          body:
            match:
              id: ${step.create.body.id}
        save:                # a step's save reads that step's response
          readId: ${response.body.id}
```

A test's `defaults:` block holds `auth`, `headers`, `query` and `expect` for every `call` step; a step's own value wins (those four written beside `steps` are V1019). `body`, `poll`, `exchange` and `save` belong on a step (beside `steps` they are V2211). A `test:` step runs the reused test as written, so it takes none of these (V2213). A step id is read as `step.<id>`; a bare `${create.body.id}` is V1019.

Secrets come from the provider in the config (`secrets.provider: env` reads the environment and `.env`). Declare each name in `.env.schema` (`USERS_TOKEN=`) and keep the value in `.env`, which is not committed. A name used but not declared is a check error (V2106). A declared name with no value stops `vc run` and `vc load` before anything is sent (V5114, exit 2). More in `auth.md`.

## Lifecycle blocks

```yaml title="services/users/setup.test.yaml"
name: Setup blocks
beforeAll:                   # once per file, before its first test
  - id: owner                # its saves are read as ${var.owner.<name>}
    call: users#createUser
    vars:
      name: File Owner
    cache:
      for: 1h                # reuse the result across runs for an hour
beforeEach:                  # before every test instance in the file
  - call: users#listUsers
tests:
  - id: readsSharedOwner
    name: Reads the user beforeAll made
    call: users#getUser
    vars:
      userId: ${var.owner.userId}
    expect:
      body:
        match:
          id: ${var.owner.userId}
```

The order is: `beforeRun` (config) → `beforeAll` → per instance `beforeEach` → `before` → the call or steps → `after` → `afterEach` → that instance's cleanups (newest first) → `afterAll` → `afterRun`.

An entry is one action:

| Action | Runs |
| --- | --- |
| `call: <fileId>#<apiId>` | An api, with optional `vars`, `body`, `expect`, `save` |
| `test: <fileId>#<testId>` | Another test's calls, with their saves |
| `function: <path>#<export>` | A TypeScript or JavaScript function, path relative to the file; its returned fields become vars (`saves: [a, b]` declares them) |
| `command: <shell>` | A shell command, for example `vc demo start --detach`; non-zero exit fails it (V5110) |

`after`, `afterEach` and cleanups run even when something failed; a failed `before` or `beforeEach` marks the test blocked. `cache` belongs on `beforeAll` or `beforeRun` actions only (V3202 elsewhere); `vc cache list` and `vc cache clear` manage it. `vc plan` lists the blocks a selection needs.

## Loops, waits and retries

```yaml title="services/users/loops.test.yaml"
name: Loops and waits
tests:
  - id: createsSeveralUsers
    name: Creates a user for each address
    before:
      - call: users#createUser
        forEach: [ann@example.com, bob@example.com]   # ${item}, ${iteration.index}
        vars:
          email: ${item}
      - call: users#createUser
        repeat: 3
        parallel: 3          # up to 3 at once
    call: users#listUsers

  - id: waitsForTheUser
    name: Waits until the user can be read
    before:
      - call: users#createUser
    call: users#getUser
    poll:
      until:
        status: 200
      every: 250ms
      timeout: 5s            # past it, the call fails with V5104

  - id: passesOnSecondTry
    name: Passes on a retry (reported as flaky)
    retry:
      max: 2            # further attempts after the first
      delay: 200ms
    call: users#listUsers

  - id: toleratesAKnownBug
    name: A known failure that does not fail the run
    allowFailure: {reason: upstream bug 123, until: 2027-01-31}   # `vc run --strict` counts it again
    call: users#listUsers
```

`retry` on a test re-runs the whole instance and marks a later pass flaky; on a step or action it re-runs just that one (`attempts` is the old name for `max` in both, V1019). `http.retry` (on an api or in the config) re-sends one request after a transport error: `http: {retry: 2}`, or `max`, `on`, `methods`, `backoff: {delay, max, jitter}`. `skip: <reason>` skips a test; `allowFailure` needs a reason (a bare `true` is V3105). `repeat: n` on a test runs n instances (`:1` … `:n`).

## Datasets

```csv
name,email
Ada Lovelace,ada@example.com
Alan Turing,alan@example.com
```

Saved as `datasets/signups.csv`:

```yaml title="services/users/data.test.yaml"
name: Data-driven tests
tests:
  - id: createsEverySignup
    name: Creates a user for each sign-up row
    examples: ${dataset.signups}   # one instance per row: users.data#createsEverySignup:1, :2
    call: users#createUser
    expect:
      body:
        match:
          email: ${example.email}
```

## Reshaping a body

`$extend` starts from another body and changes it; `$remove` drops keys:

```yaml title="services/users/reshape.test.yaml"
name: Reshaping a body
tests:
  - id: recreatesWithNewName
    name: Creates a copy of a user with another name
    steps:
      - id: original
        call: users#createUser
      - id: copy
        call: users#createUser
        body:
          $extend: ${step.original.body}   # an earlier step's response
          name: Copy of the original
          $remove: [id]
```

## Load scenario

```yaml title="load/users/browse.load.yaml"
name: Users browse mix
mix:
  - test: users.crud#listsUsers
    weight: 3
  - test: users.crud#getsCreatedUser
    weight: 1
stages:
  - duration: 3s
    users: 5
  - duration: 2s
    users: 0
thinkTime:
  min: 100ms
  max: 300ms
thresholds:
  p95:
    $lt: 200ms
  errorRate:
    $lt: 1%
abortOn: [errorRate]
```

- `mix` names existing tests; `weight` sets how often each is picked. A mix entry may have its own `thresholds`.
- `stages` ramp virtual users to `users` over `duration`; the last stage to `0` ramps down.
- `thresholds` take `p50`, `p90`, `p95`, `p99`, `max`, `errorRate`, `rps` (requests per second) and `iterations` (per second). `abortOn` stops the run as soon as one of them breaks.
- `expect: api` (the default: only each api's own `expect` counts) or `expect: all` (the tests' checks too). `rps` is requests per second and `iterations` is iterations per second. `vc load --seed <n>` replays the data.
- `vc load users.browse` exits 3 when a threshold is breached. `--json` prints one result object.

## Template roots

| Form | Value |
| --- | --- |
| `${var.name}` | A var. The most specific wins: the step's or test's `vars`, then the api's, then the active profile's, then the config's |
| `${secret.NAME}` | A secret from the configured provider |
| `${env.HOME}` | An environment variable |
| `${fake.person.fullName}`, `${fake.internet.email}`, `${fake.number.int(1, 100)}`, `${fake.lorem.word}` | Generated data, repeatable with `--seed`. A var set to a `${fake…}` is generated once per instance |
| `${response.body.id}`, `${response.headers.location}`, `${response.status}` | The current response, in `save`, `cleanup` and checks |
| `${step.<id>.body.id}` | An earlier step's (or action's) response, by its `id` |
| `${generator.teamName}` | A named generator: `generators: [{id: teamName, fake: "string.fromRegExp('[A-Z][a-z]{4,12} Team')"}]` in the config |
| `${var.<actionId>.<name>}` | A save of a `beforeAll` or `beforeRun` action with an `id` |
| `${example.name}` | The current `examples` row |
| `${item}`, `${iteration.index}` | The current `forEach` element and its position (from 1) |
| `${dataset.signups}` | Every row of `datasets/signups.csv` (or `.json`, `.yaml`), for `examples` or `forEach` |
| `${var.x \| int}` | A pipe: converts or reshapes a value (`number`, `int`, `bool`, `string`, `fromJson`, `toJson`, `toBase64`, `fromBase64`, `lower`, `upper`, `trim`, `urlEncode`, `default('x')`, `random`, `take(n)`, …; the old `json`, `jsonString`, `base64` are V1019). A pipe takes no path: save a value parsed first (`${response.body.payload | fromJson}`), then read `${var.payload.orderId}` |
