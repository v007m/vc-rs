---
name: vibranium
description: Write, run, check, debug and load-test HTTP, GraphQL, JSON-RPC, gRPC, SSE and WebSocket API tests with Vibranium (the `vc` CLI, its MCP server and its web UI). Also evaluates LLM and agent APIs (the `ai` block, `expect.scores`, judges). Use when the task involves `vibranium.config.yaml`, `*.api.yaml`, `*.test.yaml` or `*.load.yaml` files, `vc` commands (init, check, plan, run, explain, call, new, import, sync, load, history, mcp, ui), Vibranium diagnostic codes such as V2003, API auth (bearer, OAuth 2, mTLS, AWS SigV4) in those files, importing OpenAPI, Postman, HAR or curl into API tests, or adding, fixing, triaging or load-testing API tests in a project that has a `vibranium.config.yaml`.
---

# Vibranium (`vc`)

Vibranium tests APIs from plain YAML files kept in git. One binary, `vc`, checks, plans, runs, explains and load-tests them. `vc mcp` serves the same engine to agents over MCP, and `vc ui` serves a web UI with MCP at `/mcp`.

- If `vc --version` fails, `vc` is not installed: point the user at https://v007m.github.io/vc-rs/start/install/ rather than guessing a command. `vibranium` is the same command under its long name; use it when `vc` is another tool on this machine.
- The docs are at https://v007m.github.io/vc-rs/, and as plain text at https://v007m.github.io/vc-rs/llms.txt (an index) and `/vc-rs/llms-full.txt` (every page). This skill is served at https://v007m.github.io/vc-rs/skill.md and installs with `npx skills add v007m/vc-rs`.

## Read the reference files when you need them

This file covers the everyday work. The details live next to it, in `reference/` (online, each at its own URL below). Read one when the task reaches its subject:

| File | Read it when |
| --- | --- |
| [`reference/syntax.md`](https://v007m.github.io/vc-rs/skill/reference/syntax.md) | Writing tests beyond the basics: matchers, lifecycle blocks, datasets, `forEach`, `poll`, `retry`, `cache`, `saveOn`, CEL and script checks, `$extend` |
| [`reference/protocols.md`](https://v007m.github.io/vc-rs/skill/reference/protocols.md) | The api is GraphQL, JSON-RPC, gRPC, server-sent events (SSE) or a WebSocket |
| [`reference/auth.md`](https://v007m.github.io/vc-rs/skill/reference/auth.md) | The api needs credentials: `auth:` types, secrets, `.env.schema`, OAuth 2, flow logins, mTLS, AWS SigV4, redaction |
| [`reference/cli.md`](https://v007m.github.io/vc-rs/skill/reference/cli.md) | You need a command's flags, selectors, exit codes, `--set`, `VC_*` variables, imports, reports or a CI recipe |
| [`reference/agents.md`](https://v007m.github.io/vc-rs/skill/reference/agents.md) | You work through MCP, hit a policy refusal or approval, parse `--json` output or the event stream, or triage a failed run |

Evaluating an LLM or agent API (the `ai` block, `expect.scores`, judges, `summary` and `matrix`, `loop` and `tools`, the safety suite) has no file here: read the [Evaluating AI](https://v007m.github.io/vc-rs/ai/) pages, which are also in `/vc-rs/llms-full.txt`.

## File kinds

| File | Where | Holds |
| --- | --- | --- |
| `vibranium.config.yaml` | Project root, one per project | `syntaxVersion: 2`, `project`, `vars`, `profiles` (each may have an `agents` block), `auth`, `secrets`, `defaults`, `limits`, `http`, `generators`, `datasets`, `reports`, `history`, `schedules`, `plugins`, `beforeRun`/`afterRun` |
| `*.api.yaml` | `services/<service>/<service>.api.yaml` | `type` (`http` by default; also `graphql`, `jsonrpc`, `grpc`, `sse`, `websocket`), `baseUrl`, `auth` and `apis:`, the requests: method, path, query, headers, body (or a `graphql:`/`grpc:` block), vars, `expect`, `save`, `cleanup` |
| `*.test.yaml` | `services/<service>/<area>.test.yaml` | `tests:` that `call:` apis and add `expect`, `before`, `steps`, `examples`; lifecycle blocks for the file |
| `*.load.yaml` | `load/<service>/<name>.load.yaml` | A `mix` of existing tests, `stages`, `thresholds` |
| `.env.schema` / `.env` | Project root | Secret names (committed) and their values (never committed) |
| `datasets/*.csv`, `*.json`, `*.yaml` | `datasets/` | Rows for data-driven tests: `examples: ${dataset.<id>}` |
| `hooks/*.ts`, `*.js` | Anywhere, often `hooks/` | Functions that `script:` actions, `custom` checks and request hooks run; hook types come from `@v007m/vibranium-sdk` |

A "collection" from Postman, Insomnia or Bruno maps to one service folder: an api file (the requests) plus the test files that call it. `vc import postman <file>` (also `bruno`, `har`, `curl`, `http`, `openapi`, `graphql`) writes the api file for you.

A new project: `vc init` writes a config and a sample that runs green offline (`vc init --no-sample` for the config and folders only). `vc demo start --detach` starts a small users service on http://localhost:7421 (`GET`/`POST /users`, `GET`/`DELETE /users/{id}`, `ANY /echo`, SSE at `/events`, a WebSocket at `/ws`, GraphQL at `/graphql`, a gRPC `demo.v1.GreeterService` with reflection) to try things against; `vc demo stop` stops it.

## IDs

- Every item has a camelCase `id` and a free-text `name`.
- A file's ID comes from its path: `services/users/crud.test.yaml` is `users.crud`, `services/users/users.api.yaml` is `users`, `load/users/browse.load.yaml` is `users.browse`. Deeper folders add words (`services/payments/refunds/partial.test.yaml` is `payments.refunds.partial`). A file has no `id:` key of its own: do not write one (an `id:` key is V1019 with a certain fix that removes it). Definition files end in `.yaml` (or `.json`); a `.yml` file is not read and gets warning V4003 (`rename it to ….yaml`).
- A full item ID is `<fileId>#<id>`: `users.crud#getsCreatedUser`, `users#createUser`. A bare dotted word is always a file ID. Inside one api file, `cleanup: {call: deleteUser}` names a sibling api without the file ID.
- One example row or repeat: `users.crud#rejectsBadEmail:2` (rows count from 1).
- Test IDs are third-person verbs: `getsCreatedUser`, `rejectsBadEmail`, `listsUsers`. Api IDs are imperative: `createUser`, `getUser`.
- Var names end in `Id` or `Url` where that applies (`userId`, `usersUrl`). Profiles are camelCase (`dev`, `euWest`; V4004). Tags are kebab-case.

## Cheat sheet

Every block below passes `vc check` and runs against `vc demo`.

```yaml title="vibranium.config.yaml"
syntaxVersion: 2
project: shop

vars:
  usersUrl: http://localhost:7421   # the `vc demo` service

profiles:
  - id: dev
    default: true
    agents:                          # what an agent may do under this profile
      run: allow
      call: {read: allow, change: ask, delete: ask}
      write: ask
  - id: staging
    vars:
      usersUrl: https://users.staging.example

secrets:
  provider: env
  schema: .env.schema
```

```dotenv title=".env.schema"
# Names only. Values go in .env, which is never committed.
USERS_TOKEN=
```

```yaml title="services/users/users.api.yaml"
name: Users service
baseUrl: ${var.usersUrl}

apis:
  - id: listUsers
    name: List users
    path: /users                     # GET is the default method
    expect:
      status: 200

  - id: createUser
    name: Create a user
    method: POST
    path: /users
    vars:                            # defaults; a test or `vc call --var` overrides them
      name: ${fake.person.fullName}
      email: ${fake.internet.email}
    body:
      name: ${var.name}
      email: ${var.email}
    expect:
      status: 201
    save:                            # becomes ${var.userId} for what runs next
      userId: ${response.body.id}
    cleanup:                         # runs after the test that created it
      call: deleteUser
      vars:
        userId: ${response.body.id}

  - id: getUser
    name: Get a user
    path: /users/${var.userId}

  - id: deleteUser
    name: Delete a user
    method: DELETE
    path: /users/${var.userId}
    expect:
      status: [204, 404]             # any of these
```

```yaml title="services/users/crud.test.yaml"
name: User CRUD
tags: [users, smoke]                 # every test in the file gets these

tests:
  - id: listsUsers
    name: Lists users
    call: users#listUsers
    expect:
      body:
        match:
          "[0].id":
            $type: string
          "[*].name":
            $every:
              $type: string

  - id: getsCreatedUser
    name: Returns the user that was just created
    before:                          # its `save` sets ${var.userId}
      - call: users#createUser
        vars:
          email: ada@example.com
    call: users#getUser
    expect:
      status: 200
      body:
        match:
          id: ${var.userId}
      timing:
        total:
          $lt: 500ms

  - id: rejectsBadEmail
    name: Rejects a user without an email
    examples:                        # one instance per row: :1, :2
      - name: No Email
      - name: Also No Email
    call: users#createUser
    body:                            # replaces the api's body
      name: ${example.name}
    expect:
      status: 400                    # replaces the api's `status: 201`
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
          userId: ${step.create.body.id}  # an earlier step's response, by step ID
        expect:
          body:
            match:
              id: ${step.create.body.id}
```

Key points:

- A test's `expect` is merged over the api's `expect`, check by check: a test's `status` replaces the api's, other checks add up. `replace: true` drops every check the api states, keeping only the test's. `vc explain <test>` shows the merged result.
- Template roots (a root is always spelled out: a step is `${step.<id>.…}`, never `${<id>.…}`, which is V1019): `${var.x}`, `${secret.X}`, `${env.X}`, `${fake.person.fullName}`, `${response.body.id}` (in `save` and `cleanup`), `${step.<stepId>.body.id}` (an earlier step's response), `${var.<actionId>.<name>}` (what an action saved), `${generator.<name>}` (a named generator from `generators:`), `${example.name}` (a column is also `${var.name}`, so a test can read `${var.name}` with no mapping), `${item}` (in `forEach`), `${dataset.<id>}`. A `save:` in a `before` call makes the var available to the test.
- `body.match` paths are dotted (`user.address.city`), quoted when they start with `[`: `"[0].id"`, `"[*].name"`. Do not prefix them with `$`. `body.equals` compares the whole body.
- Matchers start with `$`: a plain value (equals), `$eq`/`$ne`, `$type`, `$exists`, `$empty`, `$contains`, `$startsWith`/`$endsWith`, `$regex`, `$format`, `$in`/`$notIn`, `$between`, `$lt`/`$lte`/`$gt`/`$gte`, `$length`, `$every`/`$some`/`$none`, `$allOf`/`$anyOf`/`$not`. A map of plain keys is a literal object; mixing plain and `$` keys is V2216, and a `$` matcher nested under a plain key inside an expected map is V2217: under `body.match`, name the field by its path (`payment.amount: {$gt: 0}`, not `payment: {amount: {$gt: 0}}`). `body.equals` is data, so a `$` key there is a literal key. `body.schema`, `body.size`, `cel` and `custom` check the whole response. See `reference/syntax.md`.
- `headers:` belongs on a test, a step, an api or `defaults.headers` in the config. At the top of a test file it is V1004; beside `steps` the shared `headers`, `query`, `auth` and `expect` go in the test's `defaults:` (V1019 otherwise).
- `auth: <id>` names an auth defined in the config, on a file, api, test, step or action; `auth: none` sends none. See `reference/auth.md`.
- A failed `before*` action marks the test **blocked**, not failed. `after*` actions and cleanups run even when something failed.

## The loop: check, plan, run, explain

Run every command inside the project (or pass `--project <dir>`). Prefer the `--json` forms when you parse output.

1. **Check** after every edit: `vc check` (or `vc check --json`). Exit 2 means errors; `vc run` refuses to start while any are left. Fix every error before running.
2. **Plan** to see what a selector picks, in order, without sending anything: `vc plan users.crud`, `vc plan --changed`, `vc plan -t smoke --json`.
3. **Run**: `vc run users.crud`, `vc run 'users.crud#getsCreatedUser'`, `vc run -t smoke`, `vc run --changed origin/master`, `vc run --profile staging`. `--json` prints one JSON event per line.
4. **Explain** a failure:
   - `vc history show <run> --json` gives each test's status and message, including the body diff.
   - `vc explain users.crud#getsCreatedUser` shows the request as the run sees it, with the source of every var, header and auth.
   - `vc call users#getUser --var userId=1` sends one api and prints the response, so you can compare it with the expectation.
   - `vc run --failed` reruns the tests that failed or were blocked in the last run.
5. A failing run prints `seed N`; `vc run --seed N` replays the same generated data.

Exit codes: 0 pass, 1 fail or blocked, 2 nothing ran (check errors, an empty selection, a bad flag), 3 load threshold breached, 4 sync drift, 70 internal error, 130 cancelled.

Authoring shortcuts, each followed by `vc check`:

- `vc new api users#getUser --path '/users/{userId}'` appends an api (and a base-URL var in the config when the file is new). `--from-curl '<curl>'` reads a copied curl command and never writes its credential.
- `vc new test users.crud#getsUser --from users#getUser` appends a happy-path test; fill in its `replace-me` vars. `--auth` adds a test expecting 401 without auth.
- `vc new auth <id> --type bearer` adds an auth definition to the config.
- `vc call users#listUsers --save-as-test users.crud#listsUsers --expect-field body.id` writes a test from a real response.
- `vc import openapi specs/users.yaml --id users --tests` writes apis (and tests) from a spec; `vc sync users` merges later spec changes and keeps your edits.
- `vc import graphql <schema-url-or-file> --id accounts` writes a `type: graphql` api file, one api per root field; `vc import vibranium scratchpad:<collection>` copies requests the user saved in the Client's Scratch Pad (outside any project) into the project.
- `vc rename users#create users#createUser` renames an ID and every reference; `vc fmt` rewrites files in the house style and keeps comments.
- `vc skip users.crud#listsUsers --reason "…" --until 2026-12-31` skips a test with a reason; `vc unskip` takes it back.

## Diagnostics

Every problem has a code (V1 syntax, V2 references and types, V3 lifecycle, V4 conventions, V5 run time), a file, line and column, an underlined excerpt, `help:` text and sometimes a `fix:`.

- Read the `help:` line first. It usually names the right ID or key ("did you mean `people#getPerson`?").
- `vc explain V2003` explains any code with a wrong and a right example. Every code also has a page at https://v007m.github.io/vc-rs/reference/diagnostics/.
- `vc check --fix` shows the certain fixes as a diff and asks before writing. Without a terminal, add `--yes`: `vc check --fix --yes` applies them and checks again. A certain fix has one possible meaning: a case-only change, a registered old spelling, a fitting plural or a one-meaning value. A rename to a different word, or a name-derived ID, is a suggested fix. A close-name rename, such as `did you mean `people#getPerson`?`, is a suggested fix: `--fix` does not apply it and says `no certain fixes to apply`. Read the `fix:` line and make that edit yourself if it is what you meant.
- `vc check --json` gives each fix, certain or suggested, as byte-range `edits`, if you prefer to apply them yourself.
- V4 warnings (conventions, such as V4001 for an ID that is not camelCase) appear only once there are no errors. Fix them too; they are cheap.

Codes you will meet most: V1004 (a key in the wrong place), V2003 (an unknown api or test ID), V2101 (a var nothing sets), V2106 (a secret not declared in `.env.schema`), V1019 (an old spelling, such as a file `id:`, which the path makes redundant), V2213 (a key this api type does not take), V5114 (credentials or a secret value missing at run time).

## Writing good tests

- **One api per endpoint, many tests per api.** Tests `call:` an api and override `vars`, `query`, `headers`, `body` and `expect`. Add a new api only for a new endpoint or a materially different request.
- **Assert what the test is about.** A status plus the fields that prove the behaviour (`body.match` with `$type`, `$exists`, `$contains`), not the whole body. Use `body.equals` only for small, stable bodies. Leave timestamps and generated IDs to `$type`/`$regex`, or compare them with a saved var.
- **Name the behaviour.** `id: rejectsExpiredCoupon`, `name: Rejects a coupon past its end date`. One behaviour per test; put variants in `examples` rows.
- **Each test stands alone.** Create what it needs in `before` or `steps`, read it back, and let cleanups remove it. Never rely on another test having run first or on data someone left in the environment. Share an expensive setup with `beforeAll` (its saves read as `${var.<actionId>.<name>}`), and `cache: {for: 1h}` it across runs when it is slow.
- **Every create gets a cleanup** on the api that creates it, so every caller cleans up. `vc call --no-cleanup` and `cleanup: false` leave data on purpose; say so when you use them.
- **Generated data, not fixed data.** `${fake.internet.email}` keeps runs from colliding; `--seed` replays a failure. Fixed values belong where the value is the point of the test.
- **Wait for state, do not sleep.** Use `poll: {until: …, every, timeout}` for eventual consistency. `retry: {max: 2}` (or `retry: 2`) on a test is a last resort and marks a pass after a fail as flaky; `http: {retry: 2}` (short for `http.retry.max`) re-sends one request after a transport error. Never add retries to hide a real bug.
- **Environments live in profiles.** URLs, tenants and IDs that differ between dev, CI and staging go in profile `vars`, never in tests. `baseUrl: ${var.<service>Url}`.
- **Negative and auth cases are tests too.** Bad input as `examples` rows with the error `status` (it replaces the api's); `auth: none` expecting 401; a second auth expecting 403.
- **Tag for selection.** `smoke` for the fast critical path, plus area tags (`users`, `billing`); kebab-case. CI can then run `vc run -t smoke` on every push and everything nightly.
- **Keep files small and focused**: one area per test file, a few hundred lines at most. A file's tests share its lifecycle blocks.
- **Load scenarios reuse functional tests.** A `*.load.yaml` `mix` names existing tests by ID; it never redefines requests. Set `thresholds` and start with a short, small stage.

## Guardrails for agents

- **Know where requests go.** Before `vc run`, `vc call` or `vc load`, check the active profile (`vc plan` ends its first line with it, as `profile dev`; `vc config explain profiles` says where it came from). Ask the user before sending anything to a non-local environment, and always before mutating requests (POST, PUT, PATCH, DELETE) or a load test against a shared one. Never load-test production unless the user says so in this conversation.
- **Respect the `agents` policy.** Under MCP, the profile's `agents` block decides what you may run, call and write. A refusal names the rule; do not work around it with the shell, a wider block or another profile. When a request waits for approval, tell the user to run `vc approvals` and `vc approve <id>`. Never approve your own requests.
- **Secrets never appear in files or output.** Declare names in `.env.schema`, keep values in `.env` (gitignored) or the CI's secret store, and write `${secret.NAME}`. Do not `cat .env`, echo tokens, or paste them into tests, commits or chat. `vc` redacts secret values in its output and reports; keep it that way.
- **Code runs only with consent.** `command:` and `script:` actions run local code. Add them only when the user wants that, and expect a run that reaches them through MCP to ask a person every time.
- **Leave generated files alone.** `openapi/<service>.yaml` is the snapshot `vc import` and `vc sync` maintain; source specs live elsewhere (such as `specs/`). `.vibranium/` holds history and caches; do not edit or commit it.
- **Small, checked edits.** Change one file at a time, run `vc check` after each, and show the user the diff of definitions you wrote.

## Using the MCP server

When the `vibranium` MCP server is connected (`claude mcp add vibranium -- vc mcp`), prefer its tools over the shell:

| Tool | Use it to |
| --- | --- |
| `list_definitions`, `search`, `get_definition` | Find tests and apis (`search` matches an ID or name) and read how one resolves |
| `check` | Check the project or some paths |
| `run_tests` | Run tests, selected with `ids` (`["users.crud"]`), `tags` or `grep`. With no selection it runs every test |
| `call_api` | Send one api, with `vars` (and `cleanup`) |
| `write_definition` | Write a whole definition file (`path`, `text`). It compiles first and writes nothing if the change adds an error |
| `query_history`, `explain_failure` | Read past runs and why a test failed |

- Use the exact argument names from the tool schema. An unknown or wrong argument is refused with an error of kind `arguments` that lists the ones the tool takes.
- `write_definition` never writes `vibranium.config.yaml`. Ask the user to change the config.
- MCP has no import, sync or load tool. Use the shell for those.
- Arguments, results and refusals in detail: `reference/agents.md`.

## Do

- Run `vc check` after every change, and before every run.
- Reuse apis; override `vars`, `body` and `expect` in tests.
- Give every created resource a `cleanup` on the api that creates it.
- Put environment differences in profile `vars`, not in tests.
- Declare secret names in `.env.schema` and refer to them as `${secret.NAME}`.
- Use camelCase IDs, third-person verbs for test IDs, and a `name` that says what the test proves.
- Use `--json` output when you need to read results.

## Don't

- Don't write secrets, tokens or passwords into any YAML file, `.env.schema`, a commit or a reply.
- Don't edit `openapi/<service>.yaml` or anything under `.vibranium/`.
- Don't add `id:` keys to files, or `$` to `body.match` paths.
- Don't widen the `agents` block, switch profiles or approve your own requests to get past a refusal.
- Don't send mutating requests or load to a shared environment without the user's say-so.
- Don't parse console text when a `--json` form exists.
