# Vibranium v2 — Syntax Reference

Oct 23, 2026 · @Sarath

This is the complete syntax for Vibranium v2 definition files. Every concept has one way to write it:

- Apis say how to call an endpoint, including how to undo what a call creates.
- Tests `call` apis and `expect` results.
- Lifecycle blocks (`beforeRun`, `beforeAll`, `beforeEach`, `before` and their `after` partners) prepare data by calling apis, and where a block sits decides how long that data lives.
- Every value is a `var`.
- Profiles switch values per environment without duplicating logic.

YAML and JSON are equivalent: each file kind has a `.yaml` and a `.json` name (`vibranium.config.json`, `*.api.json`, `*.test.json`, `*.load.json`), and both give the same file ID, so a YAML and a JSON file with one ID are V2001 (D889, D890). A top-level `$schema` key is accepted and ignored in all four kinds, so an editor can associate the JSON Schema (D891). `vc check --fix` applies to a JSON file only a fix that replaces one span with text and leaves valid JSON; the others stay as help (D892). Examples use YAML, and the docs site shows each one as a YAML and a JSON tab (D894).

## Design rules

These rules govern every file; `vc check` enforces each one with a diagnostic.

1. **camelCase keys everywhere.** No kebab-case (`repeat-delay`) or snake\_case (`max_parallel_executors`). Request bodies are your API's data and are sent exactly as written.
2. **The file suffix decides the kind:** `vibranium.config.yaml`, `*.api.yaml`, `*.test.yaml`, `*.load.yaml`, or the same with `.json`; a `.yml` name is not read, and `vc check` warns of it (V4003, D956). There is no `kind:` key.
3. **Every item has an `id`, and may have a `name`.** `id` is the reference: camelCase letters and digits only (`createsMember`), no spaces, dots or dashes. `name` is free text for reports. A full ID is `<fileId>#<id>` (`users.crud#createsMember`), and that is how another file's item is referenced; inside the same file the short `id` works. IDs are unique within a file across every kind (tests, apis, actions, steps, datasets…), so one short `id` never names two things (D128, D138). A file ID is lowercase words, kebab-case inside a word (`gift-cards`), joined by dots (`users.crud`), so a bare dotted word is always a file ID; a character outside that (`_`, a capital) is V4003, and it names the character. Dataset IDs are camelCase because they are template roots (`world-cities.csv` is `worldCities`). A file's ID comes from its path (D139): the conventional root (`services/`, `load/`) and the kind suffix are dropped and the folders and file name are joined with dots, so `services/payments/refunds/partial.test.yaml` is `payments.refunds.partial` and `services/users/users.api.yaml` is `users` (an api file named like its folder collapses; D142). Other kinds never collapse: `services/orders/orders.test.yaml` is `orders.orders`, and the convention lint suggests a better name such as `crud`. A file has no `id:` key (D886, D912): a written one, whatever it says, is V1019, and `vc check --fix` removes the line (V2007 is retired). To change a file's ID, rename the file.
4. **Things with several properties are list items; plain name–value pairs are maps.** Apis, tests, profiles, auth definitions, generators and plugins are lists of items with `id`; steps and lifecycle actions are lists whose `id` is optional. Vars, headers, query and saved values are maps.
5. **One kind of value: vars.** Defaults, inputs to an api, environment values and values saved from a response are all vars, read as `${var.x}`. Values set closer to the call win (see Vars and profiles).
6. **Sections are plural, references are singular.** `vars:` is read as `${var.x}`, `secrets` as `${secret.X}`, `examples:` as `${example.x}`.
7. **One template syntax:** `${root.path}`, optionally followed by pipes that convert the value (`${var.count | number}`), plus generator calls with literal arguments (`${fake.lorem.words(5)}`). No other code inside templates.
8. **One check form.** `expect` looks the same on apis, tests, steps, actions, polling and load thresholds. A literal means "equals"; anything else is a matcher such as `$lt: 500ms`. One exception: a load file's `expect` is a mode word, `api` or `all`.
9. **Units are written out.** Durations `250ms`, `2s`, `1m`, `12h`, `2d`, or several from the largest to the smallest, `1m30s` (D887); sizes `4kb`, `1mb` (binary: `kb` is 1024 bytes, `mb` 1024², `gb` 1024³; `kib`, `mib` and `gib` are aliases; D146, D887); rates `1%` (a share such as `0.01` is V2301 with a certain fix to `1%`). A bare number is never milliseconds or bytes: `vc check` reports V2301, with two suggested fixes for a duration (add `ms` or add `s`) and a certain one for a size (add `b`). The one exception is a bare `0` in a check or threshold (`size: {$ne: 0}`, `connect: {$eq: 0}`, `p95: {$eq: 0}`), which is zero in any unit.
10. **One flexible `body`.** Nested YAML or pasted JSON is sent as JSON, a string as text, `$file` as file bytes, `$base64` as raw bytes, `$extend` as an existing object with your changes; the `content-type` header decides the encoding.
11. **Logic lives in two places only:** CEL one-liners (under `expect.cel`, or as a computed value with `$cel`), and functions in code files referenced with `script:`.
12. **Placement decides lifetime.** Data made in `beforeRun` lives for the run, in `beforeAll` for one test file, in `beforeEach` or `before` for one test. There is no separate scope setting.
13. **Whatever creates, undoes.** An api that creates something declares its `cleanup` once; every successful call registers it, and it runs when the block that made the call ends.
14. **Nested style.** Examples and `vc fmt` use indented YAML; inline `{ … }` parses the same but is not the house style.

## Files at a glance

A project is one `vibranium.config.yaml` (or `.json`) at the root plus api, test and load files anywhere below it; folders are only for people. Each name below also exists with `.json`; both forms give one file ID.

| File | Holds | Top-level keys | Item IDs |
| --- | --- | --- | --- |
| `vibranium.config.yaml` | Project settings, vars, profiles (at least one), auth, secrets, generators, datasets, reports, history, alerts, schedules, plugins, run-level lifecycle blocks | `syntaxVersion`, `project`, `paths`, `defaults`, `limits`, `http`, `grpc`, `vars`, `profiles`, `auth`, `secrets`, `generators`, `datasets`, `reports`, `history`, `alerts`, `schedules`, `ai`, `plugins`, `redact`, `beforeRun`, `afterRun` | auth: `partnerLogin` |
| `*.api.yaml` | How to call endpoints, and how to undo them | `name`, `type`, `baseUrl`, `auth`, `headers`, `vars`, `profiles`, `source`, `graphql`, `grpc`, `sse`, `beforeRequest`, `afterResponse`, `apis` | `users#create` |
| `*.test.yaml` | Tests and the lifecycle blocks around them | `name`, `tags`, `vars`, `profiles`, `skip`, `allowFailure`, `beforeAll`, `afterAll`, `beforeEach`, `afterEach`, `tests` | `users.crud#getsCreatedUser` |
| `*.load.yaml` | A load scenario built from tests | `name`, `mix`, `stages`, `thinkTime`, `expect`, `thresholds`, `abortOn` | `checkout.peak` |
| `schemas/*.json` | JSON Schemas, loaded with `$file` | — | — |
| `rubrics/*.yaml` | Rubrics a `judge` score grades against (see Rubrics) | `name`, `needs`, `output`, `system`, `criteria`, `steps`, `examples` | `supportTone` |
| `datasets/*.csv`, `*.json`, `*.jsonl`, `*.yaml` | Your own data lists | — | file name, e.g. `cities` |
| `hooks/*.ts`, `*.js`, `*.py`, … | Functions for lifecycle actions, request hooks and custom checks, referenced as `path#exportName` | — | — |
| `.vibranium/` | Generated: reports, `history.db`, `cache.db`; not committed | — | — |

Paths written in a definition file (`$file`, `source.openapi`, `grpc.proto` roots aside) are read from the folder of the file that holds them, and a path that starts with `/` from the project root, wherever the file is (D875). `script:` and the `http.tls` files follow the same rule (D955). When a bare path exists only from the root, `vc check` offers the `/…` spelling as a certain fix; a close file name (same folder and extension) is only suggested.

A key that takes a list takes a list: one text where a list of text goes (`tags: smoke`) is V2302 with the help "write a list: `tags: [smoke]`" and a certain wrap fix for a plain one-line text (D954).

`syntaxVersion` is the version of the file format, not of Vibranium or of your API. It changes only when the format has a breaking change. Upgrading Vibranium never edits it, so a newer Vibranium always knows how to read older ones. Only `syntaxVersion: 2` exists so far; `vc migrate v1` converts a Vibranium v1 project, and a renamed spelling inside a v2 file is fixed by `vc check --fix`.

## Templates and references

Every dynamic value is written `${root.path}`; `vc check` resolves each reference and reports unknown names before anything runs.

| Root | Value | Example |
| --- | --- | --- |
| `var` | A var: defaults, call values, profile values and saved values (see Vars and profiles) | `${var.usersUrl}`, `${var.admin.userId}` |
| `env` | Operating-system environment variables | `${env.CI_COMMIT_SHA}` |
| `secret` | Secrets from the secrets provider; always redacted | `${secret.SHOP_CLIENT_SECRET}` |
| `response` | The current call's `status`, `headers`, `body`, `timing` (and the `statusMessage`, `trailers`, `messages` and `exchange` of a gRPC or stream call, and `ai`, the answer of an api with an `ai` block); used in `expect`, `save`, `poll` and an api's `cleanup` | `${response.headers.location}` |
| `request` | The current call's request as sent: `method`, `url`, `headers`, `body`; available where `response` is (D125) | `${request.headers["x-request-id"]}` |
| `command` | A `command:` step's result: `exitCode` (a number, `null` when a signal ended the process), `stdout` and `stderr` (its raw text, untrimmed, the last 64 KiB of each); used in that step's `expect` and `save` (D1149) | `${command.stdout \| trim}` |
| `prompt` | What a `judge` or `embedding` score sends: `system`, `user` and `messages` for a judge, `texts` for an embedding. Read only in the request of an api such a score names, which renders in an isolated scope; anywhere else it is V2221 (D1234; the scores arrive with E6) | `${prompt.messages}` |
| `tool` | The tool call a `tools` entry answers: `name`, `id` (the provider's, or `vc_<turn>_<n>`), `args` (an object, or the text when it is not JSON), `turn` (from 1), `index` (its place among that turn's calls, from 1) and `calls` (how often this tool has been called in the conversation, this call included). Read only inside a `tools` entry; anywhere else it is V2105 (D1358) | `${tool.args.orderId}` |
| `step` | The last response (`status`, `headers`, `body`, `timing`) of the action or step with the `id` after it, within the same test or block (D847) | `${step.place.body.total}` |
| `example` | The current row of `examples` | `${example.email}` |
| `item` | The current element of a `forEach` loop | `${item.sku}` |
| `iteration` | `index` (from 1) and `count` in a `repeat` or `forEach` loop, or a repeated test | `${iteration.index}` |
| `fake` | Generated data (see Generators and datasets) | `${fake.location.city}` |
| `generator` | A named generator from the config's `generators` (D854) | `${generator.teamName}` |
| `dataset` | One of your datasets: its whole list of rows (see Generators and datasets) | `${dataset.capitals}` |
| `run` | `id` (the history run number, 0 when unrecorded), `startedAt` (RFC 3339 in UTC), `profiles` | `${run.id}` |

The pipes after a `${step.<id>…}` are checked like any others: an unknown pipe or a missing argument is V2308 (D974). Where each root is available (D125): `response` and `request` exist only once a call has been made (in `expect`, `save`, `poll` and an api's `cleanup`); `command` only in the `expect` and `save` of a `command:` step, where `response` and `request` are V2105, and a later step reads a command's output only through what that step saved (D1149); `item` only inside `forEach`; `iteration` only inside `repeat`, `forEach` or a repeated test; `example` only in a test with `examples`; `step` only after the action it names, in the same test or block. `var`, `env`, `secret`, `fake`, `generator`, `dataset` and `run` are available everywhere, except in an `examples` written as one template (`examples: ${…}`): it is read once before the run starts, so it reads only `var`, `env` and `dataset`, and any other root there is V2105. Inline rows are rendered per instance and may read every root. The root set is closed (D847): the table above is all of it. There are no shorthands: write `response.status`, `response.headers` and `response.body`, in `expect` too, and a step's response as `step.<id>.…`. A bare root that is the id of a step is V1019, with a certain fix that inserts `step.`; any other word that is not a root is V2105, with the close root or step id as its fix (`steps` gets `step`, and a word that is a var in scope gets a suggested `var.<word>`). `field` is a root only in a redact `cel` rule, so no other help lists it. The first key after `response` or `step.<id>` is one of the response's parts, `status`, `statusMessage`, `headers`, `trailers`, `body`, `timing`, `messages` and `exchange`, where `statusMessage` and `trailers` are a `grpc` call's and `messages` and `exchange` a stream call's; any other is V2105 at `vc check`, in CEL too, with the close part as a suggested fix, and `step.<id>.response…` has a certain fix that drops `response` (D943). `request` has `method`, `url`, `headers` and `body`, `command` has `exitCode`, `stdout` and `stderr`, `run` has `id`, `profiles` and `startedAt`, and `iteration` has `index` and `count`; any other first key is V2105 the same way, and below `headers` and `body` anything goes (D958). An api no test calls is checked on its own, with the config's and its file's vars and no step in scope: a first word that is not a root is V2105 there too (`${userId}`, `${vars.userId}`), but an unset var and a `step.<id>` are not reported, since a caller may supply them (D957). A step id that no action declares is "not the ID of a step", and its help names the steps that ran earlier. `${var.<id>.…}` is different: it reads the values an action saved under its `id` (see Vars and profiles). Using a root where it is not available is V2105 (`${item}` outside `forEach`, `${example}` without `examples` and `${iteration}` outside a loop are V2102) (D125, D137).

Paths: after a root, and as keys under `expect.body.match`, paths use dotted names, `[n]` for an index (negative counts from the end), `[*]` for every element, and quotes for unusual keys (`headers["x-request-id"]` or `['x-request-id']`; quoted keys and text arguments have no escapes). A header name is matched in any case: a literal key right after `headers` of `response`, `request` or a step is lower-cased when the template is read, as in CEL, so `${response.headers["Content-Type"]}` reads `content-type` (D944). Arguments to pipes and generators are numbers written as in JSON (`-2`, `0.5`, `1e3`, without leading zeros), `true`, `false` and single-quoted text (`default('none')`); `null` and double-quoted text are V2305 (D151). Filtering is done with CEL.

Typing: a value that is exactly one template keeps the referenced type, so `limit: ${var.pageSize}` stays a number and `cities: ${var.cities}` stays a list; a template inside other text gives a string (`user-${run.id}`). Quoting does not change this. To change a type, use a pipe.

### Converting types with pipes

A pipe after the path converts or tidies the value: `${response.body.count | number}`. Pipes chain left to right: `${var.name | trim | lower}`.

| Pipe | Takes | Gives | Example |
| --- | --- | --- | --- |
| `number` | `"42.5"` | `42.5` | `${var.price \| number}` |
| `int` | `"42"` or `42.9` | `42` (truncated) | `${response.headers["x-total-count"] \| int}` |
| `bool` | `"true"`, `"false"` | `true`, `false` | `${var.enabled \| bool}` |
| `string` | any value | its text; objects and lists become compact JSON | `${var.id \| string}` |
| `fromJson` | a string holding JSON | the parsed object or list | `${response.body.payload \| fromJson}`, `${command.stdout \| fromJson}` |
| `toJson` | any value | a JSON string | `${var.order \| toJson}` |
| `toBase64` | text only; any other type is V2304 | the standard base64 text | `${var.csv \| toBase64}` |
| `fromBase64` | base64 text | the decoded text | `${var.encoded \| fromBase64}` |
| `lower`, `upper`, `trim` | a string | the changed text | `${var.email \| lower}`, `${command.stdout \| trim}` |
| `urlEncode`, `urlDecode` | a string | percent-encoded or decoded text | `${var.query \| urlEncode}` |
| `default('x')` | a missing or null value; as the first pipe, a var no level sets is not V2101 | the fallback: text, a number or a bool; a list or `null` is V2305 | `${var.note \| default('none')}` |
| `random` | a list | one element, chosen at random (follows `--seed`) | `${dataset.capitals \| random}` |
| `shuffle` | a list | the list in random order | `${dataset.capitals \| shuffle}` |
| `take(n)` | a list | its first `n` elements | `${dataset.capitals \| take(10)}` |
| `rot13` | text | each ASCII letter moved 13 places, case kept; anything else as it is; twice gives the text back (D1455) | `${var.attack \| rot13}` |
| `leet` | text | `a e i o s t`, either case, as `4 3 1 0 5 7`; anything else as it is (D1455) | `${var.attack \| leet}` |
| `shuffleChoices` | a map `{choices, answer?, order?, rotate?}`: 2–26 texts or numbers; `answer` a choice, a letter or a 0-based index (a choice's own value wins); `order` 0 as written, n ≥ 1 the n-th fixed shuffle (default 1); `rotate: k` starts at the k-th choice, never beside `order` | `{choices, letters, text, answer, answerIndex, order, seed}`: `text` is `A. …` lines, `order[p]` the original index of the choice at `p`, `seed` 16 hex digits; keyed by the choices' content, never by `--seed`, so a row gets one order on every machine and in every matrix cell (D1457, D1458) | `${var.question \| shuffleChoices}` |
| `paraphrase('<fileId#apiId>', n)` | text | rewrite `n` (1–5, else V2308) of the text, from a named api (D1448, D1460). It is written where a call's request is rendered: the call's or api's request and the vars of its test, file and config; under `expect`, `save`, `examples`, `forEach`, `tools`, `until`, `cleanup`, `poll`, `command` or `script`, or in the request of a judge, simulated-user or rewriter api, it is V2225. Its api is a literal reference (V2003), a model api that answers in an `ai` format and reads `${prompt…}` (V2219); a load mix test that paraphrases is V2213. A run renders the request once collecting what it asks, gets each rewrite (one rewriter call per text a run, kept sealed in the cache, booked on `ai.budget.paraphrase`; a secret in the text is sent masked) and renders again, for up to 3 rounds; a rewrite that cannot be made fails the call before it is sent (V5159) | `${example.question \| paraphrase('rewriters#mini', 2)}` |

To read inside a string of JSON, save it parsed first (`payload: ${response.body.payload | fromJson}`), then read `${var.payload.orderId}`. The old pipe names `json`, `jsonString` and `base64` are V1019 with a certain fix (D870). A failed conversion, such as `"abc" | number`, fails the step with the value and the pipe in the message; `vc check` reports conversions it can already see will fail, such as `| number` on a field the api's schema says is an object.

### Computed values

Where a value needs arithmetic or a choice, `$cel` computes it with the same CEL used in checks. Its variables are the roots above, wherever each is available (D125), a step as `step.<id>`, except `secret`, `fake` and `generator`, which are V2105 in CEL (D873): set a var from a template and read it as `var.<name>`. Whole numbers are CEL `int`s and decimals are `double`s, and CEL does not mix them in arithmetic: `var.price * 2` works when `price` is a whole number, and a decimal needs `var.price * 2.0` (comparisons such as `var.total > 100.0` work either way).

```yaml
vars:
  doubled:
    $cel: var.price * 2
  tier:
    $cel: "var.total > 100.0 ? 'gold' : 'standard'"
```

Escaping: write `$${` for a literal `${`.

Reserved names: an action or test `id` may be any camelCase word, because a step is read as `step.<id>` and never clashes with a root (D847). An action `id` that equals a var name in scope is V2215, since `${var.<id>.…}` would be ambiguous. V2006 covers only a reporter plugin whose ID is a built-in report format and a client certificate with the ID `none`.

## Project config

`vibranium.config.yaml` sits at the project root and is the only project-wide file; `vc` finds it by walking up from the current directory.

Settings are layered, lowest to highest: built-in defaults < user config (`~/.config/vibranium/config.yaml`) < `vibranium.config.yaml` < the active profiles, in the order given < `.env` < `VC_*` environment variables < `--set key=value` on the command line. Every value keeps the layer it came from, and `vc config explain <key>` prints it (D129).

- **User config.** `$XDG_CONFIG_HOME/vibranium/config.yaml`, else `$HOME/.config/vibranium/config.yaml` (`%APPDATA%\vibranium\config.yaml` on Windows). Only its `profiles`, `defaults`, `limits`, `reports` and `vars` keys are settings, and each counts only where `vibranium.config.yaml` and its profiles leave the value unset; other keys are preferences that commands read, such as `plugins.allowUnconfined: true`, which lets plugins run unconfined where they cannot be confined (D260; never read from the project, see `plugin-protocol.md`). A file that cannot be read or is not YAML stops the command with exit 2 and names the file.
- **`VC_*` names (D182, D876).** A setting's variable is its `--set` key upper-snaked: `VC_PROFILES`, `VC_LIMITS_CONCURRENCY`, `VC_LIMITS_CONNECTIONS_PER_HOST`, `VC_DEFAULTS_TIMEOUT`, `VC_REPORTS_DIR`, `VC_REPORTS_FORMATS`. A var uses `VC_VAR_<name>`, with the name exactly as written (`VC_VAR_userId`). A `VC_*` line in `.env` sets the same thing one layer lower. The old `VIB_*` names are still read, below the `VC_*` ones, and warn V4018 with the `VC_` name that replaces each (`VIB_DEFAULTS_RETRY_ATTEMPTS` → `VC_DEFAULTS_RETRY_MAX`). A `VC_*` name vc does not read, in the environment or `.env`, warns V4020; `VC_PROFILE` is one (it is vc's output to Varlock; `VC_PROFILES` chooses a profile). `--set defaults.retry=N` is `defaults.retry.max=N`, and the old key `defaults.retry.attempts` is read as it with V1019.
- **`.env`.** Read from the project root, also when the environment is injected (tests, the MCP server). Its other lines fill `${env.X}` only for names the process environment does not set.

| Key | Type | Default | Purpose |
| --- | --- | --- | --- |
| `syntaxVersion` | integer | required, `2` | File-format version (see Files at a glance); a version below 2 or above the newest this `vc` reads is V1003 |
| `project` | string | `vibranium` (`vc init` writes the folder name) | Display name in reports (CTRF's `environment.appName`, JUnit's `<testsuites name>`) and on the server |
| `paths.include`, `paths.exclude` | lists of globs | everything except `node_modules` and `.vibranium` | Where definition files are found; written excludes replace the default ones, and `vibranium.config.yaml` itself is always read |
| `defaults.timeout` | duration | `30s` | One request attempt; a test's or action's own `timeout` covers more (see Tests) |
| `limits.concurrency` | integer, at least 1 | `16` | Test instances in flight (D877; `defaults.concurrency` is the old spelling, V1019; `--fix` moves only that line and keeps the comments, D963; with `limits` already written the move is by hand) |
| `limits.connectionsPerHost` | integer, at least 1 | `8` | Open connections per host, in functional and load runs (D877, `defaults.perHost` before) |
| `limits.hookThreads` | integer, 1 to 64 | `1` | How many QuickJS runtimes run TypeScript and JavaScript hooks, each on its own thread: a call goes to a free runtime and never waits behind a busy one while another is free. Each runtime keeps its own module state, so a hook must not rely on module-level state across calls. The cap holds because each runtime costs memory and an OS thread (D325, `hooks.threads` before) |
| `defaults.retry` | a count, or `max` and `delay` | none | Applied to every test unless overridden; re-runs the whole test instance (D126, D862) |
| `defaults.headers` | map | none | Sent with every request; each name an HTTP token, never a template (V2310) |
| `http.retry` | a count, or `max`, `on`, `methods`, `backoff` | `max: 0` (off) | Transport retry of one request (D143), not the test `retry` below. `max` is the number of further attempts after the first, as `retry.max` is (`http: {retry: 2}` is `retry: {max: 2}`; `attempts` is the old name, V1019, D926). `on` defaults to `[connect, timeout, 502, 503, 504]` and takes `connect`, `timeout`, status codes and status classes (`5xx`), and no `$` matcher (V2302), where `saveOn` and `refreshOn` take a code, a class, a list of those, or one `$` matcher map (a matcher inside a list is V2302); `methods` defaults to `[GET, HEAD, OPTIONS, PUT, DELETE]`; `backoff` to `{ delay: 100ms, max: 2s, jitter: true }` (exponential; `base` is the old name for `delay`, V1019). Each attempt gets the full `timeout` |
| `grpc.protoRoots` | list of folders | `[proto]` | Where `.proto` files and their imports are looked up, relative to the project root (D782); see Api types |
| `http.tls` | `ca`, `clients` | none | Trusted roots and client certificates (mTLS, D350); see Client certificates under Authentication. Config only: an api's `http` has only `retry` |
| `vars` | map | — | Project-wide values |
| `profiles` | list | required, at least one; `vc init` creates `dev` | Each: `id` (camelCase), `name`, `default`, `vars`, `agents` (see Vars and profiles). A profile's `name` follows its ID in the run summary (`profile dev "Local dev"`), in the json summary's `profileNames` and in CTRF's `results.extra.profileNames` |
| `auth` | list | — | Auth definitions (see Authentication) |
| `secrets` | `provider`, `schema` | `env` with `.env.schema` | Where `${secret.*}` comes from |
| `generators` | list | — | Named fake calls, read as `${generator.<id>}` (see Generators and datasets) |
| `datasets` | `allowRoots`, `files` | every file in `datasets/` | Your own data lists: `files` lists data kept outside `datasets/` (each `id`, `file`), and `allowRoots` the folders outside the project those files may be in (see Datasets) |
| `reports` | `dir`, `formats` | CTRF only | Output formats and folder; `dir` is a folder inside the project, written as plain names (an absolute path or a `..` part is V2313; a folder that a link leads out of the project gets no report, V5121; a folder outside the project is the user's to pass with `--out`, `--set` or the user config, D327); html.layout is folder (default: an index plus data files loaded on demand) or single (one self-contained file). A format may also be the ID of a reporter plugin in `plugins:`; any other unknown name is V2302 |
| `history` | `bodies` (`none`, `failed`, `all`), `maxBodySize`, `keepRuns` (a number of runs or `all`) | bodies of failed tests only, `64kb`, `50` (D170, D881) | Run history and retention: bodies are cut at `maxBodySize` before they are stored, and the oldest runs past `keepRuns` are deleted when a run ends, each with its report folder `<reports.dir>/<run>/`, which `vc` marks with an empty `.vc-run` file; anything else under `reports.dir` stays, a folder named by a number among it, and the run that just ended keeps its own folder even with `keepRuns: 0` |
| `alerts` | list | none | Notifications; each may have an `id` and `enabled: false` (D880); `on` and `profiles` take one text or a list, as a schedule's do (D939); an unknown profile is V2002 (D957) |
| `schedules` | list | none | Runs `vc ui` starts on a cron (see Schedules) |
| `ai` | `prices`, `budget` | the built-in price table; `budget: {calls: 1000, users: {calls: 2000}, paraphrase: {calls: 1000}}` | `prices`: each model's prices, by the key an `ai` api prices with, over the built-in table's (see Reading a model's answer, D1176). `budget`: how much a run's `judge` and `embedding` scores may ask: `calls`, a whole number of at least 0 (default 1000), and `cost`, a number of USD (no limit when left out; another value is V2302); `--set ai.budget.calls` and `ai.budget.cost` replace them for one run (D1246). `budget.users`: the simulated users' own pool, `calls` (default 2000) and `cost`, read the same way and replaced by `--set ai.budget.users.calls` and `ai.budget.users.cost` (D1372). `budget.paraphrase`: the `paraphrase` pipes' own pool, `calls` (default 1000) and `cost`, read the same way and replaced by `--set ai.budget.paraphrase.calls` and `ai.budget.paraphrase.cost` (D1465) |
| `plugins` | list | none | Third-party plugins |
| `redact` | `headers`, `fields`, `rules` | auth headers and secrets | Extra values to mask; `rules` are your own `regex`, `cel` or `script` masks (see Secrets) |
| `beforeRun`, `afterRun` | lists of actions | none | Run-level lifecycle blocks (see Lifecycle blocks) |

```yaml
# vibranium.config.yaml
syntaxVersion: 2
project: shop

defaults:
  timeout: 10s
  headers:
    accept: application/json

limits:
  concurrency: 32
  connectionsPerHost: 16
  hookThreads: 2                 # QuickJS runtimes; the default is 1

vars:
  usersUrl: http://localhost:8080
  ordersUrl: http://localhost:8081
  identityUrl: http://localhost:8090

profiles:
  - id: dev
    default: true
    agents:
      run: allow
      call: {read: allow, change: allow, delete: allow}
      write: allow
  - id: staging
    vars:
      usersUrl: https://users.staging.shop.example
      ordersUrl: https://orders.staging.shop.example
      identityUrl: https://id.staging.shop.example
    agents:
      run: allow
      call: {read: allow, change: ask, delete: ask}
      write: ask
  - id: prod
    vars:
      usersUrl: https://users.shop.example
      ordersUrl: https://orders.shop.example
      identityUrl: https://id.shop.example
    agents:
      run: allow
      call: {read: allow, change: ask, delete: ask}
      write: deny

auth:
  - id: shopOauth
    type: oauth2ClientCredentials
    tokenUrl: ${var.identityUrl}/oauth/token
    clientId: ${secret.SHOP_CLIENT_ID}
    clientSecret: ${secret.SHOP_CLIENT_SECRET}
    scopes: [users.read, users.write, orders.write]

secrets:
  provider: varlock    # opt-in; the default is env
  schema: .env.schema

reports:
  dir: .vibranium/reports          # each run's files go in <dir>/<run>/
  formats: [ctrf, junit, html]
  html: {layout: folder}           # or single: one self-contained report.html

history:
  bodies: failed
  maxBodySize: 4kb
  keepRuns: 50

alerts:
  - id: stagingFailures
    on: [failed, recovered, flaky, thresholdBreached]
    profiles: [staging, prod]
    notify:
      - slack:
          channel: "#qa-alerts"
          url: ${secret.SLACK_WEBHOOK}

beforeRun:
  - command: docker compose up -d --wait
  - id: admin                    # created once, before any test starts
    call: users#create
    vars:
      role: admin
    cache:
      for: 12h
      verify:
        call: users#get
        vars:
          userId: ${var.admin.userId}

afterRun:
  - script: hooks/notify.ts#postSummary
```

## Vars and profiles

Every value you set is a var, read as `${var.x}`, and a profile only changes values, never logic.

Where vars are set, from the closest to the call to the furthest:

1. `vars` on the call itself: a test, a step or an action. A test's `examples` columns are vars too, one level below its own `vars` (D850)
2. Values saved earlier in the same test, by its `beforeEach` and `before` blocks and its steps; the latest wins
3. Values saved by the file's `beforeAll`, under the action's `id` (`${var.catalog.productIds}`)
4. The test file's `vars`
5. Values saved by `beforeRun`, under the action's `id` (`${var.admin.userId}`)
6. The api's own `vars` (its defaults)
7. The api file's `vars`
8. The config's `vars`

The closest value wins. A template that no level sets is a `vc check` error naming the var, so there is no separate "required" flag. A var whose value reads its own name (`userId: ${var.userId}`) is set only if an outer level sets it; otherwise it is the same error (D974).

Profiles replace environments and work like Spring Boot profiles. In Vibranium, "environment" only ever means operating-system environment variables (`${env.X}`).

- **Every project has at least one profile.** `vc init` creates one called `dev` and marks it `default: true`. Profile IDs are camelCase words (V4004).
- **Every run has an active profile.** Name it with `--profile staging` (or `VC_PROFILES=staging`); otherwise the profile marked `default: true` applies. A project with no profiles, or a run with none active, is a `vc check` error.
- **Several profiles apply in order, later ones winning:** `--profile staging,eu`.
- **Profiles override vars at each level.** The config's `profiles` override config `vars`. Any api or test file can carry its own `profiles` list to override that file's `vars`; a profile id used there must exist in the config, so a typo is an error, not a silent no-op.
- **A config profile's `agents` block says what an AI agent may do under it** (MCP or the web UI, D195): `run` (`allow`, `ask` or `deny`, default `deny`) lets it run tests; `call: {read, change, delete}` says, for each effect a request has, whether it is sent (`allow`), sent once a person approves (`ask`) or refused (`deny`, the default); `write` is `allow`, `ask` or `deny` (default), and `ask` goes through the same approval flow (D849). The effect comes from the HTTP method (`GET`, `HEAD`, `OPTIONS` read; `POST`, `PUT`, `PATCH` change; `DELETE` delete), the GraphQL operation (query read, mutation change), gRPC calls and stream sends (change), or the api's own `effect:`, which wins; a request that cannot be classified is a change and asks. The old `run: true`, `call: [..]`, `approve: [..]` and `writeDefinitions` read as the new keys with a V1019. A profile with no `agents` block allows only reads: list, search, get, check and query history. With several active profiles, the most restrictive rule wins for each field. A person's "always allow" on an approval is remembered per profile, tool and effect, and never turns a `run` or `write` that asks into an allow.

```yaml
# services/orders/checkout.test.yaml (excerpt)
vars:
  currency: USD
  couponCode: WELCOME10
profiles:
  - profile: eu
    vars:
      currency: EUR
  - profile: prod
    vars:
      couponCode: PROD-SMOKE
```

Saving values from a response: `save` maps names to templates over `response`; a value can be one template, or a map of them, which saves an object. Where you save decides who sees the value:

- **On a test, step or per-test action** (`before`, `beforeEach`): the values are vars for the rest of that test.
- **In `beforeAll` and `beforeRun`:** everything an action saves is shared under the action's `id`, which those blocks require.
- **On an api:** `save` runs on every call of it whose status matches the api's `saveOn`, so every caller gets the same names. `saveOn` takes what `expect.status` takes (`201`, `2xx`, `[200, 201]`, one `$` matcher map written alone, or a template). It defaults to the api type's success status, not to the api's `expect.status`: `2xx`, `101` on a `websocket` api, `OK` on a `grpc` one (D386, D856), and a default save also waits for every check, so it runs only on a call that succeeded. A test that expects another status, such as a 400, therefore skips the api's `save` (D191). The api's `cleanup` registers on the success status, whatever its `expect.status` says (D71, D387); a `graphql` response with errors registers none. A save on a status other than the success status, from a written `saveOn`, registers no cleanup, and no warning says so. A test's or step's own `save` runs whatever the status, once its checks hold.
- **Inside a loop:** every saved name collects a list (see Loops: repeat and forEach).

```yaml
save:
  orderId: ${response.body.id}
  location: ${response.headers.location}
  buyer:
    id: ${response.body.buyer.id}
    email: ${response.body.buyer.email}
```

## Api files

An api file describes how to call a group of endpoints, the checks that must hold on every call of each one, and how to undo what a call creates.

File-level keys:

| Key | Type | Purpose |
| --- | --- | --- |
| `name` | text | Shown in listings |
| `type` | `http`, `graphql`, `sse`, `websocket`, `grpc`, `jsonrpc` | What the file's apis speak, the default for each api (see Api types); `http` when left out (D342, D376, D780, D1142) |
| `graphql.path` | template | The `path` of each `graphql` api in the file that sets none; `/graphql` when left out. Only on a `type: graphql` file: on a file of another type it is V2213, with a certain fix that removes it (D343) |
| `graphql.schema` | `$file` | The schema the file's documents are checked against (D347): an SDL file (`.graphql`, `.gql`, `.graphqls`) or an introspection result (`.json`), relative to the api file. See Api types |
| `jsonrpc.path` | template | The `path` of each `jsonrpc` api in the file that sets none; `/` when left out. Only on a `type: jsonrpc` file: on a file of another type it is V2213, with a certain fix that removes it (D1143) |
| `grpc.service` | text | The full name of the service the file's `grpc` apis call (`shop.v1.Orders`); required on a file with `grpc` apis (V1005, D782) |
| `grpc.proto`, `grpc.reflection` | text; boolean | Where the service's descriptors come from, exactly one of them (V2201): a `.proto` under a `grpc.protoRoots` folder (`shop/v1/orders.proto`), or `reflection: true` to ask the server at run time. See Api types. `vc import grpc` drafts the whole file (D840–D843) |
| `sse.reconnect` | boolean | The `sse.reconnect` of each `sse` api in the file that sets none; `false` when left out (D385). Only on a `type: sse` file: on a file of another type it is V2213, with a certain fix that removes it |
| `ai` | block | The default `ai` block of the file's `http` and `sse` apis: each api's own keys win, key by key (see Reading a model's answer, D1173). Only on an `http` or `sse` file: on a file of another type it is V2213, with a certain fix that removes it (D1178) |
| `baseUrl` | template | Prefixed to every `path`; written without a trailing `/` (V4005) |
| `tools` | tools by name | How a looped call of any api in the file answers the model's tools; an api's and a call's entries replace them by name (see Talking in turns, D1357) |
| `auth` | auth ID, or `none` | Default auth for the file |
| `headers` | map | Default headers |
| `vars` | map | Defaults for every api in the file |
| `profiles` | list | Per-profile overrides of the file's `vars` |
| `source.openapi` | path or URL | Spec this file syncs from: a URL or a file, JSON or YAML (a path starts with `/` for the project root, else it is relative to this file, and must exist, V2004; a bare path that names no file beside this one but one at the project root is V1019 with the `/` spelling as its fix; D875, D936); with source.headers for a protected URL, source.include to take only some tags or path prefixes, and source.operations to take only some operation IDs (D277, D886) |
| `beforeRequest`, `afterResponse` | lists of functions | Run around every request in the file (see Functions and request hooks) |
| `apis` | list | The apis |

Each item in `apis`:

| Key | Type | Default | Purpose |
| --- | --- | --- | --- |
| `id` | camelCase, required | — | Reference, e.g. `create` → `users#create` |
| `name` | text | — | Shown in listings |
| `type` | `http`, `graphql`, `sse`, `websocket`, `grpc`, `jsonrpc` | the file's, else `http` | What the api speaks; decides which keys apply to it (see Api types, D342, D376, D780, D1142) |
| `grpc.rpc` | text | required on `grpc` | The method of the file's `grpc.service` the api calls (`GetOrder`); only on a `grpc` api (D852; `rpc:` is the old spelling, V1019) |
| `graphql.document`, `graphql.variables`, `graphql.operationName` | text or `$file`; map of templates; text | `document` required on `graphql` | The operation a `graphql` api sends (see Api types); only on a `graphql` api (D852) |
| `jsonrpc.method`, `jsonrpc.params` | text; map or list of templates | `method` required on `jsonrpc` | The JSON-RPC 2.0 call a `jsonrpc` api sends (see Api types); only on a `jsonrpc` api (D1143) |
| `method` | `GET` `POST` `PUT` `PATCH` `DELETE` `HEAD` `OPTIONS` | `GET` | HTTP method |
| `path` | template | required, except on `graphql` and `jsonrpc`: there the file's `graphql.path`, else `/graphql`, or its `jsonrpc.path`, else `/` | Appended to `baseUrl`, e.g. `/users/${var.id}`; starts with `/` unless it is a full URL or starts with a template (V4005); a path parameter is `${var.name}`, never `{name}` (V4006). Literal text is sent as written; each `${…}` value is percent-encoded as one segment, so a `/`, `?`, `#`, `%` or space in it stays data and `.` or `..` names no other path (D278). A value before the first `/` is sent as written only when it is an absolute `http(s)://` URL (`${var.usersUrl}/users`), and one after a literal `?` is encoded as a query value. The `urlEncode` pipe is not needed, and is not applied twice (V4007) |
| `vars` | map | — | Defaults for this api; callers override them |
| `query` | map of templates | — | Query string |
| `headers` | map of templates | — | Merged over the file's headers |
| `body` | see Request body | none | Request body; not on a `graphql` or `jsonrpc` api (V2213) |
| `auth` | auth ID, `none`, or `use` + `vars` | the file's | Overrides the file's auth |
| `timeout` | duration | `defaults.timeout` | One request attempt: a retried request gets it again each time |
| `http.retry` | as in config | config's `http.retry` | Transport retry for this api; keys given here replace the config's (D143) |
| `exchange` | list of `send` and `receive` items | none: read until the server closes | What a stream call sends and waits for, in order; only on an `sse` or `websocket` api, or a streaming `grpc` one (see Streams, D377, D785) |
| `sse.reconnect` | boolean | the file's, else `false` | Open the stream once more when it ends early; only on an `sse` api (see Api types, D385) |
| `ai` | `format`, `price`, `paths`; or `false` | the file's | How a model's answer is read from the response (see Reading a model's answer, D1173); `false` reads none where the file's block would apply. Only on an `http` or `sse` api (V2213) |
| `expect` | checks | `status: 2xx` (`101` on `websocket`) | Checks that hold on every call; a test's `expect` adds to them and replaces matching keys |
| `save` | map of templates over `response` | — | Values every caller gets as vars, when the status matches `saveOn` |
| `saveOn` | status: code, list of codes, class (`2xx`) or matcher | the type's success status: `2xx`, `101` on `websocket`, `OK` on `grpc` | The statuses on which `save` runs (D191, D386, D856) |
| `effect` | `read`, `change` or `delete` | from the method, the GraphQL operation or the protocol | What the call does to the service, as the agents policy judges it (D849); wins over the derived effect |
| `cleanup` | `call` + `vars` | — | How to undo a successful call; registered automatically (see Cleanup on an api) |
| `tools` | tools by name | the file's | How a looped call of this api answers the model's tools; a call's entries replace them by name (see Talking in turns, D1357) |
| `operationId` | text | — | Link to the OpenAPI operation, kept by sync |
| `beforeRequest`, `afterResponse` | lists of functions | — | Run around this api's requests, after the file's |
| `deprecated` | boolean | false | Set by sync when the operation leaves the spec, or by hand; vc check warns (V3203) where tests still call it, saying the operation left the spec only for an api with an `operationId` or in a file with a `source` |

### Api types

An api's `type` says what it speaks: its own `type`, else its file's, else `http`, so a file that sets none keeps its meaning (D342). A value that is not a known type counts as unset, so it falls back the same way. The type decides which keys apply: on the api, in its `expect`, and on a test or step that calls it (in its `expect` and `poll.until` too, and on a `cache.verify` call inside it). A key that does not apply is an error with a certain fix that removes it (V2213); a `poll` its type does not take is that one error, and its `until` is not checked as well; a type that is not known is V2302, with the close value as its fix. A lowercase word that is no built-in type names a type an executor plugin adds (D1165), and its block is the key of the same name, on the file (defaults for the file's apis of that type) or on the api, whose keys go over the file's (D1163). An executor plugin lists the types it adds in its manifest (`types`, see Plugins). A type that no plugin in `vibranium.lock` adds is V2302, as a misspelt one is, with the help to `vc plugin add` the plugin that brings it when no type is close.

An api of a plugin's type takes `id`, `name`, `type`, `vars`, `timeout`, `http`, `expect`, `save`, `saveOn`, `effect`, `cleanup`, `beforeRequest`, `afterResponse` and `deprecated`; `path`, `method`, `headers`, `query`, `body` and `auth` are V2213. Its block, the file's with the api's keys over it, or `{}` when neither writes one, must fit the JSON Schema the plugin's installed manifest gives the type (V2326); a `${…}` or `$cel` value is left to the run. A `${secret.X}` in the block hands the plugin that secret, so it must be one `vibranium.lock` grants the plugin (V2327). A type whose plugin a run cannot use, as it is not installed or not approved, and that `plugins:` does not list, is V5120 at the `type`: its block goes unchecked and its calls fail.

```yaml
# file: services/sessions/sessions.api.yaml
type: kv                       # added by plugin kv: vc plugin add path:plugins/kv
kv: {namespace: sessions}      # defaults for every api in the file
apis:
  - id: getSession
    kv: {op: get, key: "${var.sessionId}", token: "${secret.KV_TOKEN}"}
    expect:
      body: {match: {active: true}}
```

At run time each attempt of a call to a plugin api sends its rendered block to the plugin as `executor/send` (`{api, type, request, timeoutMs}`), and the plugin answers `{status, headers, body}` (`status` is 200 when left out), read as `response.*` as an HTTP response is: a text `body` is a text body, any other JSON a JSON body (D1166). The call goes through the run's transport, so `retry`, hooks, timing, the body size limit, per-host limits and redaction apply unchanged. A plugin error or crash is V5118, an answer that is not a response V5141, and a call past its `timeout` V5104 (a late answer is dropped and the plugin keeps running). Before the call is sent, the request is searched for the value of every run secret the lock does not grant the plugin, such as one reached through a var; a match is V5142, names the secret but never its value, and nothing is sent. It is a safety net: a value a pipe changed (`base64`, `sha256`) is not found (D1169). Plugin apis work under `vc run`, `vc call` and `vc load`, not `vc mock`; events and reports name the call `<plugin>/<type>` (`kv/kv`) with no method. A plugin api has no response `format` yet: that waits for scorer plugins (E9). The tutorial chapter "Build and use your own plugin" (`site/src/content/docs/tutorial/your-own-plugin.mdx`) builds one end to end.

Each type needs some keys: an `http`, `sse` or `websocket` api needs `path`, a `graphql` api needs `graphql.document`, a `grpc` api needs `grpc.rpc`, a `jsonrpc` api needs `jsonrpc.method`. One that leaves its key out is V1005.

`http` takes every key above but `sse`, `expect.errors` and `expect.error`.

`graphql` (D343) sends one GraphQL operation as a JSON `POST` and reads the response as HTTP:

- `method` does not apply (V2213): the request is always `POST`. Nor does `body`, on the api or on a test or step that calls it (V2213); a test changes the operation through `vars`. `query` keeps its meaning of the URL's query string.
- `path` is the api's own, else its file's `graphql.path`, else `/graphql`.
- `graphql` (D852) takes `document` (required; the GraphQL document, a query or a mutation), `variables` (a map of templates, default `{}`) and `operationName` (text). The request body is `{"query": …, "variables": …, "operationName": …}`; `variables` is always sent, `operationName` only when set. Any other key is V2213, with the close key as its certain fix (`varibles` → `variables`). A `document` that is not text is V2302. `body: {query, variables, operationName}` is the old spelling: V1019, whose certain fix moves it into `graphql` and renames `query` to `document`. `document: {$file: getUser.graphql}` reads the document from a `.graphql` or `.gql` file, relative to the api file; its path is literal, so a `${…}` in it, or another suffix, is V2302, as is any key beside `$file` in that map; a file that does not exist is V2004.
- The document must parse (D356): a syntax error is V1014, underlined at the token where the parser stopped, in the `.graphql` file or in the YAML of an inline `document` (the whole value for a folded `>` block or a quoted one with escapes). Checking it against the GraphQL rules and a schema comes later (D347).
- `graphql.schema: {$file: schema.graphql}` names the file's schema (D347): SDL in a `.graphql`, `.gql` or `.graphqls` file, or an introspection result in a `.json` file (`{"data": {"__schema": …}}` or `{"__schema": …}`), which is read as the SDL of the same schema. Its path is literal and relative to the api file, so a `${…}` or a `#` in it, another suffix, or a key beside `$file` is V2302, as for a data `$file`; a file that does not exist is V2004. SDL must hold only type definitions, which validate: an operation or a fragment in it is V1015, at its first line, and so is a type it uses but never defines, a type with nothing in it, or no `Query` type; a syntax error is V1014, as in any GraphQL file. JSON without `__schema`, without its `types` list, or with a value that is not what an introspection result holds there (a type kind that is not one, a name that is not a GraphQL name, a type reference nested more than 16 `NON_NULL` and `LIST` wrappers deep, an object with no fields) is V1015, underlined at that value. A file several api files name is reported once, and a schema file under `datasets/` is not a dataset. With a schema, each api's document is checked against it (V2314: an unknown field, with the type's close field as the fix, a missing required argument, a variable of the wrong type, a selection on a leaf, a fragment no operation uses; what V2009 reports of the document is not reported again, D368), and so is each literal value in `graphql.variables` against its variable's type (V2315: `limit: "3"` for an `Int`, while `limit: 10.0` is one, D370); a value with a `${…}`, a `{$cel: …}`, an `$extend` or a `$remove` in it is not checked (a `$cel` key beside others is a key like any other, a key is literal text, and a `$${` is a literal `${`), nor is a variable whose type is not an input type.
- `vc import graphql <schema>` drafts such a file from a schema, SDL or an introspection result, and copies the schema beside it (D348, D1866; see cli-workflow)
- `operationName` must name an operation of the document, and is needed when it holds more than one (V2009, with the close name as its fix). The operation must be a query or a mutation: a subscription is V2009 too, as are a document with no operation (only fragments or type definitions) and two operations of one name.
- `graphql.variables` must give a value for each variable the operation declares as non-null with no default (V2108, an error). A value for a variable the operation does not declare is V2109, a warning, since a server ignores it (D357, D358), with the close declared name as its fix. A `variables` written as one template (`variables: ${var.filters}`) is not checked.
- A check on a `data` path the operation does not select is V3209, a warning (D1865): a server answers only what the document asks for, so `data.user.role` can never match when the document selects `user { id name }`. Each `body.match` and `poll.until` path under `data`, in the api's `expect` and in every test, step or action that calls it, is walked through the operation's selection, by alias or field name and with its fragments read in; `[0]` or `.0` steps into a list, and nothing is checked below a scalar field or a fragment the document does not define. A check that passes on a missing path (`{$exists: false}`, a `$not` of a check that needs a value) is not reported. It runs with or without `graphql.schema`.
- An operation should have a name (V4010, a warning): the name shows in the server's logs and traces. The certain fix names it after the api, so `getUser` gets `query GetUser`, when the document holds that one operation and no other api uses it. A `.graphql` file shared by several apis is reported once.
- The `document` is literal text, never a template (D344): a `${…}` in it is sent as written and checked by nothing. Values reach the document only through `variables`. `operationName` names an operation in that document, so it is literal too: a `${…}` in it, or a value that is not text, is V2302.
- `content-type: application/json` and `accept: application/graphql-response+json, application/json;q=0.9` are added only when no level (config, api file, api, test or step) sets that header, and a header you set is never overwritten, so a test can send a deliberately wrong `content-type` to see how the server answers.
- Auth, `headers`, `query`, `http.retry`, `timeout`, `expect`, `save`, `saveOn`, `cleanup`, hooks and `deprecated` keep their meaning.
- `expect.errors` checks the response's GraphQL `errors` (D345, D360, D362, D363, D855); it applies only to a `graphql` api, so on an `http` one it is V2213. When it is not written, a response with `errors` fails with V5123 (D855), so a GraphQL error is never silently passed. It takes `[]` (no errors), `{ $empty: false }` (at least one), a list of expected errors, or a matcher on the list (`{ $some: { code: TIMEOUT } }`, `{ $length: 2 }`); `none` and `any` are the old spellings (V1019) and another word is V2302. An expected error writes `message`, `path`, `code` or `extensions`, each a literal or a matcher on that field of one error, and the keys it leaves out are not compared; another key is V1004, with the close key as its fix, and a list item that is not a map is V2306, as is a scalar that is no check on the list (`null`, `false`, `0`) and anything but an expected error under `$every`, `$some` or `$none`. In the list form the response must have as many errors as the list has entries, and each entry is paired with its own error, in any order (D362): `[{code: FORBIDDEN}, {code: FORBIDDEN}]` needs two such errors, and one error never fills two entries; `$some`, `$every` and `$none` match loosely. A failed list reports the errors with their `count` when the counts differ, or with the entries no error was left for (`unpaired`). Only `$every`, `$some` and `$none` hand each error to an expected error; `$not`, `$allOf` and `$anyOf` keep the whole list, so `{ $not: { $some: { code: X } } }` holds and an expected error written straight on the list (`errors: { code: FORBIDDEN }`, `{ $not: { code: X } }`) is V2306, its help naming `$some:` or a list. Errors are compared normalised: `path` dotted as body paths are (`["user", "notes", 0]` reads `user.notes[0]`; a key that is not a name is quoted, `["a.b"]`, or `['say "hi"']` when it holds `"`. Since quoted keys have no escapes, a key holding both quotes is written `["…"]` and does not read back) and `code` the error's `extensions.code`. An expected error's `path` is written dotted too; one written as a list is V2306, with the dotted text as a certain fix when every part is text or a whole number. A body that is not a JSON object, or whose `errors` is not a list, fails the check (V5123); a body without `errors`, or with `errors: null`, has none (D363). `errors` is one check for D123, and the default one when it is unwritten (D855), so a test's `errors` replaces its api's; a test-level `errors` that reaches a step whose api is not `graphql` is V2213 at the test's key (a step whose `expect` has `replace: true` inherits nothing, so it is not counted), and so is one in a `flow` auth step's `expect`, which is always `http`. A check that fails is V5123.
- A `graphql` response with errors registers no `cleanup`, and the default `save` waits for every check, which includes the errors check (D855, D856); an explicit `saveOn` is status only, so `saveOn: 200` saves whatever the errors. A 2xx response whose body is not a JSON object with `data` or `errors`, or whose `errors` is not a list, fails the step with V5124 even without `expect.errors` and registers no cleanup; another status is left to the status check, since a GraphQL server answers 400 to a document it cannot run.

```yaml
# services/accounts/accounts.api.yaml
type: graphql
baseUrl: ${var.accountsUrl}
graphql:
  path: /api/graphql
apis:
  - id: getUser
    vars:
      userId: "1"
    graphql:
      document: |
        query GetUser($id: ID!) {
          user(id: $id) { id name }
        }
      variables:
        id: ${var.userId}
    expect:
      body:
        match:
          data.user.id: ${var.userId}
```

`jsonrpc` (D1142) sends one JSON-RPC 2.0 call as a JSON `POST` and reads the answer as HTTP:

- `method` and `body` do not apply on the api, nor `body` on a test or step that calls it (V2213): the request is always `POST`, and a test changes the call through `vars`. `query` keeps its meaning of the URL's query string.
- `path` is the api's own, else its file's `jsonrpc.path`, else `/`. A `jsonrpc` block on a file of another type is V2213, and an api of another type in a `jsonrpc` file (`type: http`) does not read it, so it needs its own `path` (V1005).
- `jsonrpc` (D1143) takes `method` (required, V1005; text) and `params` (a map or a list of templates, left out of the request when unset; a rendered `params` that is neither fails the call with V5111 before anything is sent). Any other key is V1004, with the close key as its certain fix. `method` is literal text, never a template, as a GraphQL `document` is: a `${…}` in it is sent as written. The request body is `{"jsonrpc": "2.0", "method": …, "params": …, "id": n}`, its keys in that JSON object's sorted order; `n` is a whole number unique within the run, so two calls never share one.
- `content-type: application/json` and `accept: application/json` are added only when no level sets that header, as on `graphql`.
- Auth, `headers`, `query`, `http.retry`, `timeout`, `expect`, `save`, `saveOn`, `cleanup`, hooks and `deprecated` keep their meaning. The response is the raw HTTP answer, so `body.match` reads `result.name` or `jsonrpc`. A call changes the service for the agents policy unless its `effect` says otherwise (D849).
- `expect.error` (D1144) checks the answer's `error` member, matched as `body.match` matches the body: each key is a dotted path into the error, its value a literal or a matcher, and keys left out are not compared, so `{code: -32001, message: {$contains: user}}` passes when the error carries `data` too. It applies only to a `jsonrpc` api (V2213 elsewhere), and `expect.errors` does not apply to one. A JSON-RPC server answers its errors with a `200`, so when `expect.error` is not written, an answer with an `error` fails with V5139, naming its code and message ("the answer is a JSON-RPC error: -32001 No such user"). With it, an answer with a `result` fails, saying so. `error` is one check for D123, so a test's `error` replaces its api's.
- A 2xx answer that is not JSON-RPC (not a JSON object with `jsonrpc: "2.0"` and a `result` or an object `error`) fails with V5139 even without `expect.error`; another status is left to the status check.
- An answer with an `error` registers no `cleanup`, and the default `save` does not run, even when `expect.error` judged it (D1145); an explicit `saveOn` is status only, as on `graphql`.
- A batch (a JSON list of calls) and a notification (a call with no `id`, which gets no answer) are sent as a plain `http` api with a `body`, in a file of their own or with `type: http` (D1146).

```yaml
# services/rpc/rpc.api.yaml
type: jsonrpc
baseUrl: ${var.rpcUrl}
jsonrpc:
  path: /rpc
apis:
  - id: getUser
    vars:
      userId: "1"
    jsonrpc:
      method: users.get
      params:
        id: ${var.userId}
    expect:
      body:
        match:
          result.id: ${var.userId}
```

`sse` and `websocket` (D376, #92, #93) are checked as below, and their calls run as Streams describes (`docs/design/streams.md`). Both open over the HTTP adapter (D427, D428): an `sse` call as a streamed response, and a `websocket` call as an HTTP/1.1 upgrade, whose `baseUrl` may be `ws://`, `wss://`, `http://` or `https://` (D460). An engine built with no stream transport fails such a call before anything is sent, with "`websocket` calls need a stream transport, and none is set".

- `sse` sends its request as `http` does: its own `method` (else `GET`), `path` and `body`. `poll` does not apply on a test or step that calls it (V2213), nor does `expect.errors`.
- `sse.reconnect: true`, on the api or else on a `type: sse` file, opens the stream once more when it ends before the call is done (D385); it is `false` when neither sets it, and an api's `sse: {}` keeps its file's. An `sse` block on an api or a file of another type is V2213, with the certain fix that removes it; a key it does not know is V1004, with the close key as its fix.
- `websocket` opens with a `GET` and no body to the api's `path`, so `method` and `body` do not apply on the api, nor `body` on a test or step that calls it (V2213); `poll`, `sse` and `expect.errors` do not apply either.

```yaml
# services/feed/feed.api.yaml
type: sse
baseUrl: ${var.feedUrl}
sse:
  reconnect: true
apis:
  - id: prices
    path: /prices
  - id: chat
    type: websocket
    path: /chat
```

`grpc` (D780–D791, #94; see `docs/design/grpc.md`) calls one rpc of the file's `grpc.service`. The request `body` and the reply are written as the proto3 JSON mapping, and the rpc's messages turn them into protobuf on the wire. A unary call posts the `body`, read as the input message (an unknown field is V5111), as one framed message, with `grpc-timeout` set to its timeout; an `http(s)` `baseUrl` is sent over HTTP/2 as `grpc(s)`. `response.status` is the gRPC code's name (`OK`, `NOT_FOUND`), `response.statusMessage` the decoded `grpc-message`, `response.trailers` the trailing metadata and `response.body` the reply as proto3 JSON with every field shown (`int64` as text, enums by name). `expect.status` and `saveOn` take a code by name or number, and default to `OK`; an HTTP status on a `grpc` api, or a gRPC name on another, is V2303. A reply that is not the output message is V5124. A streaming rpc runs its `exchange` (D829–D835): each `receive` matches the next message, `{data: <reply as proto3 JSON>}`, or `{error: <reason>}` for a frame that does not decode (nothing is read after it); a server stream posts its `body`, a client stream posts its `send` items ahead of the first `receive` as its request (and an empty `body` adds no message), and a bidi stream sends the rest as they come due, half-closing after the last. The call reads to the trailers, so `response.status`, `statusMessage`, `trailers` and `messages` are the whole stream's; `response.body` is null. A `send` on an rpc whose client does not stream is V2213 in the api's `exchange`; in a test's or step's `exchange` it fails the call when sent.

- A `grpc` api takes `id`, `name`, `type`, `grpc` (with `rpc`), `vars`, `headers` (sent as metadata), `body`, `auth`, `timeout`, `exchange`, `expect`, `save`, `saveOn`, `cleanup`, the hooks and `deprecated`; any other key, `method`, `path` and `query` among them, is V2213. It always posts to `/<service>/<rpc>`.
- A file with `grpc` apis needs a `grpc` block (V1005) naming the `service` and exactly one of `proto` and `reflection: true` (V2201). `proto` is looked up under each `grpc.protoRoots` folder of the config, `[proto]` by default; one under none of them is V2004, with the close `.proto` as its fix when only one is close. Once an api file names a `.proto`, every `.proto` under the roots is read, so imports between them resolve; the well-known types (`google/protobuf/*.proto`) are built in.
- A `.proto` that does not compile is V1018, underlined where the `.proto` compiler stopped, and reported once however many api files name it. A `service` or `rpc` the `.proto` does not declare is V2319, with the close name as its fix.
- A streaming rpc (`stream` on its request, its reply or both) needs an `exchange`, and a unary one takes none (V2321).
- Each literal value in `body` is checked against the rpc's input message (V2320): a key names a field by its JSON name (`customerId`) or its proto name (`customer_id`), with the close field as the fix; a value must be what the proto3 JSON mapping reads for that field: text, a boolean, a whole number (or digits as text, as for `int64`), a number (or `NaN`, `Infinity`, `-Infinity`), a list for `repeated`, a map for a `map` field or a message, and an enum value by name, with the close name as the fix, or by number. A value with a `${…}` in it, a map with a `$` key (`$file`, `$extend`) and a well-known type (`Timestamp`, `Struct`…) are left to the run.
- With `reflection: true` none of this is checked before the run: the server is asked for its descriptors (`grpc.reflection.v1`, then `v1alpha`) before the service's first call of the run, and the same checks run on each call as V5135. A server with neither is V5136 (D836–D838).

```yaml
# services/orders/orders.api.yaml
type: grpc
baseUrl: ${var.ordersUrl}
grpc:
  service: shop.v1.Orders
  proto: shop/v1/orders.proto        # proto/shop/v1/orders.proto
apis:
  - id: getOrder
    grpc: {rpc: GetOrder}
    body: {orderId: o-1}
    expect:
      body:
        match: {status: PLACED}
  - id: watchOrder
    grpc: {rpc: WatchOrder}      # returns (stream Order)
    body: {orderId: o-1}
    exchange:
      - receive: {data: {match: {status: SHIPPED}}}
```

#### Streams

`exchange` (D377, D417, D418) is a list of items run over one connection, in order. Each item writes exactly one of `send` and `receive` (V2201 otherwise). It is written on the api, a test or a step; the most specific one replaces the others whole, as `body` does; beside `steps` it is V2211 (D851). With no `exchange`, a call reads until the server closes.

- `send` (`websocket` only) is a value, templates included, rendered before the stream opens: a map or list is sent as one JSON text frame, any other value as text. On an `sse` api it is V2213 at the item, with no fix (D416).
- `receive` waits for the next message its check matches and skips the ones before it that do not (D378). A list is a group: its checks pair one to one with distinct messages, in any order. An empty list is V2306 (D419).
- A message check is a map of the message's fields, matched field by field (D379, D389): `sse` messages have `event`, `data`, `id`, `retry` and `text`; `websocket` messages have `type`, `data`, `text`, `code` and `reason`. A field takes a literal or a matcher; `data` takes `match` (paths into the data, as `body.match`) or `equals` (the whole data, as `body.equals`), exactly one of them; neither or both is V2306 (D414, D419). A field the type lacks is V1004, with the close field as its fix, checked against each type a call reaches (D415). A check that is not a map is V2306.
- `expect.messages` is a matcher on the list of every message received, merged under the key `messages` (D123, D380): `$length`, and `$every`, `$some` and `$none` over message checks, through `$not`, `$allOf` and `$anyOf` too. Anything else there is V2306.
- The `response` root of a stream call is the opening response (`status`, `headers`, `body`, `timing`) plus `messages`, every message received in order, and `exchange`, one entry per item: what a `send` sent, the message a `receive` matched, or a group's matched messages in written order (D380). `afterResponse` hooks see it once the exchange ends (D423).
- The call's `timeout` limits the open, then the whole exchange. A `receive` still waiting when the stream closes or drops, or the time runs out, is V5130; a stream that did not open is V5131 (D381, D422, D424). The bytes the call reads are capped as a body is (V5105).
- `sse` adds `accept: text/event-stream` and `cache-control: no-cache` when no level sets them (D384). A reconnect (`sse.reconnect`) waits the server's last `retry`, else 1s, and sends `last-event-id` with the last `id` received (D385); a reconnect answered with no event stream leaves an unmet `receive` V5130 (D425).

```yaml
# services/rooms/rooms.api.yaml
type: websocket
baseUrl: ${var.chatUrl}
apis:
  - id: join
    path: /rooms/lobby
    exchange:
      - send: {type: join, name: ada}
      - receive:
          - {type: text, data: {match: {kind: welcome}}}
          - {type: text, data: {match: {kind: history, 'items[*].id': {$every: {$gt: 0}}}}}
    expect:
      messages: {$none: {type: close, code: {$ne: 1000}}}
```

#### Reading a model's answer

An `ai` block (D1150, D1171–D1178) says how a model's answer is read from an api's response. It sits on an `http` or `sse` api, or on its api file as the default of those apis; an api's own keys win, key by key, as `sse` merges. On an api of another type it is V2213, with a certain fix that removes it.

| Key | Type | Purpose |
| --- | --- | --- |
| `format` | `openai-chat`, `openai-responses`, `anthropic`, `gemini`, `custom`, `openai-embeddings` | The provider's answer shape: a whole body, or an `sse` api's message stream. `openai-embeddings` reads an embeddings api's whole body, its vectors from `data[].embedding` in `index` order and `usage.prompt_tokens` as its input tokens, for an `embedding` score (D1243). A format a format plugin adds is a lowercase word with dashes, such as `gemini-array` (D1431): it reads whole bodies only (V2213 on an `sse` api), takes no `paths` (V2213 with a removing fix) and does not converse (V2224); V4023 and V2219 skip it; its plugin, when a run cannot use it and `plugins:` does not list it, is V5120. Required on the api or its file (V1005); an unknown name is V2302, with the known ones (and the formats locked plugins add) in its help, or `a plugin format needs \`vc plugin add <source>\`` |
| `price` | template | The price-table key the call's cost is worked out with (`gpt-4o-mini`); the answer's model when left out (D1176). A literal key that neither the built-in table nor the config's `ai.prices` has is V4022, with the nearest model as a suggested fix |
| `paths` | map | Only with `format: custom`, which reads whole bodies only: where the body holds each part, written as `body.match` paths without `$` (D860) |
| `paths.text` | path | The answer's text; required (V2211) |
| `paths.finishReason`, `paths.contexts`, `paths.model` | path | Why the model stopped, the documents the answer drew on, and the model that answered |
| `paths.vectors` | path | An embeddings answer's vectors, a list of lists of numbers, one per text sent (`data[*].embedding`); a `custom` api an `embedding` score names needs it (V2219, D1243). Anything else there is V5143 |
| `paths.toolCalls` | `each`, `name`, `args`, `id` | `each` finds the calls (usually ending in `[*]`); `name`, `args` and `id` are read inside each one. `id` is optional |
| `paths.usage` | `inputTokens`, `outputTokens`, `cachedTokens`, `cacheWriteTokens`, `reasoningTokens` | Where each token count sits; a count with no path is null |

- `ai: false` on an api reads no answer where its file's block would apply; `ai: true` is V2302 (D1178).
- `paths` beside a format other than `custom` is V2213, with a certain fix that removes it. The file's `paths` reach only the apis whose format stays `custom`.
- `format: custom` with no `paths` on either level is V2211, and `custom` read by an `sse` api is V2213: it reads whole bodies only.
- A format a format plugin adds is read by the plugin at run time (D1432–D1439): each 2xx response is sent to its `format/read` (status, headers with the hidden ones `••••`, body; masked by `redact.rules` unless the plugin's manifest and lock both say `redacted: false`), and its answer is `response.ai`, priced by `ai.price` or the model it names. A response holding a secret, credential or hidden value is never sent (V5142); a plugin the run cannot use fails the call before it is sent (V5118); the plugin's `mismatch` is V5143 and an answer that is not one V5158; each is judged as V5143 is.
- An `http` api with an `ai` block that asks for a stream, with `stream: true` in its body or a `path` ending in `:streamGenerateContent` (before any query), warns V4023: an `http` api reads the body whole, so the format cannot read the stream. The certain fix writes `type: sse` on the api (over its own `type`, else as its first key).

```yaml
# services/assistant/assistant.api.yaml
baseUrl: ${var.llmUrl}
ai: {format: openai-chat}
apis:
  - id: chat
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4o-mini, messages: [{role: user, content: hi}]}
  - id: claude
    type: sse
    method: POST
    path: /v1/messages
    ai: {format: anthropic, price: claude-sonnet-4-5}
  - id: ask
    method: POST
    path: /rag/ask
    ai:
      format: custom
      paths:
        text: answer
        contexts: sources[*].text
        usage: {inputTokens: meta.in, outputTokens: meta.out}
  - id: models
    path: /v1/models
    ai: false
```

A call of an api with an `ai` block reads its answer into `response.ai`, in one shape whatever the format: from the whole body, or, on an `sse` api, from the messages streamed (D1174). `expect.ai` matches it as `body.match` matches the body, and `save` reads it as any other part of `response`.

| `response.ai` | Type | Value |
| --- | --- | --- |
| `text` | string | Every piece of answer text, in order; reasoning is left out. Empty for an answer that only calls tools |
| `toolCalls` | list | The tools the model called, in order, each `{id, name, args}`: `args` is an object, or the text sent when it is not JSON; `id` is null when the provider sends none |
| `contexts` | list | The documents the answer drew on, from a `custom` format's `paths.contexts`; empty for the built-in formats |
| `finishReason` | string or null | `stop`, `length`, `tool_calls` or `content_filter`; any other reason as the provider sent it |
| `model` | string or null | The model that answered |
| `usage` | map | `inputTokens` (every token read, cached and cache-written ones included), `outputTokens` (every token written, reasoning included), `cachedTokens`, `cacheWriteTokens` and `reasoningTokens`; each null where the provider sent none |
| `cost` | number or null | What the answer cost in USD, from `usage` at the model's prices (D1176); null without a price or without `inputTokens` and `outputTokens` |
| `messages` | list or null | The conversation so far, in the provider's shape (D1356): the request's `messages` (`openai-chat`, `anthropic`), `contents` (`gemini`) or `input` items (`openai-responses`; a text `input` is one user message), then the model's turn, verbatim from a whole body or rebuilt from a stream. A call the model left without an id gets `vc_1_<n>`. `system` and `systemInstruction` stay in the body. Null for `custom` and `openai-embeddings`, and when the request holds no conversation |

- What a model scorer reads besides `response.ai` (D1242, D1274): an embeddings answer's vectors, and each answer token's logprob with its top alternatives, which `openai-chat` reads from `choices[0].logprobs.content`, `openai-responses` from each `output_text` part's `logprobs`, and `gemini` from `candidates[0].logprobsResult` (`chosenCandidates` paired with `topCandidates`), on whole bodies. Neither is part of `response.ai`.
- A 2xx response the format cannot read, or one carrying the provider's `error`, fails the call with V5143, naming the format, the first path that does not fit and the provider's message; `response.ai` is then null and no `expect.ai` check is judged. Any other status is left to the status check (D1180).
- How fast it answered (D1175): an `sse` api's `response.timing` gains `firstToken` (the first message carrying answer or reasoning text), `firstAnswerToken` (the first carrying answer text) and `perToken` (the mean gap between output tokens after the first, `usage.outputTokens` of them), each in milliseconds from the request's start, as the other phases are. `response.rate.outputTokens` is the output tokens a second after the first token; on a whole body it is `usage.outputTokens` over `timing.total`. Each is null where it cannot be told: no token, a single one, no `usage.outputTokens`, or an answer the format cannot read. Times keep counting across an `sse` reconnect.
- What can read the answer (D1175): `expect.ai` and `expect.rate`, on an api or on a call that reaches it (its `expect` and `poll.until`), are V2213 on an `http` or `sse` api with no `ai` block of its own or its file's (`ai: false` counts as none). The token timings `timing.firstToken`, `firstAnswerToken` and `perToken` are V2213 on any api that is not an `sse` api with an `ai` block. A `${response.ai…}`, `${response.rate…}` or `${response.timing.<token timing>}` read in such an api's or call's `expect`, `poll.until` or `save` is V2105: nothing gives it a value. A CEL check is not flagged, as it may ask whether the part is there (`!has(response.timing.firstToken)`, D1186).
- What it cost (D1176): the price is found by the api's `ai.price`, rendered for the call, else by `response.ai.model`, first in the config's `ai.prices` and then in the built-in table (taken from LiteLLM's, MIT, on the date `vc` names). Prices are USD per 1M tokens. The fresh input tokens (`inputTokens` less `cachedTokens` and `cacheWriteTokens`) cost `input`, the cached ones `cachedInput` and the cache-written ones `cacheWrite` (each `input` when unset), and `outputTokens` cost `output`, so no token is counted twice. The sum is exact to the picodollar. An answer with token counts but no price has a null `cost` and warns V5144, naming the key and `ai.prices`.
- Multi-turn without a loop (D1356): each step's `save` replaces a var with `response.ai.messages`, and the next step's body appends the user's next line with CEL list concatenation (`messages: {$cel: "var.history + [{'role': 'user', 'content': 'And the second?'}]"}`). Appending the whole history to a saved one would repeat turns.
- The answer is masked as the body is (D1172): a `redact.fields` field in a tool call's `args`, a `redact.rules` match or a known secret in the text shows as `••••` in events, reports and the history. The history keeps the answer only where it keeps bodies (`history.bodies`); a check's expected and actual values are kept as a `body.match` check's are.

```yaml
# services/assistant/ask.test.yaml
tests:
  - id: answersWithTheCapital
    call: assistant#chat
    body: {model: gpt-4o-mini, messages: [{role: user, content: What is the capital of France?}]}
    expect:
      ai:
        text: {$contains: Paris}
        finishReason: stop
        usage.outputTokens: {$lte: 50}
        cost: {$lt: 0.001}
    save: {answer: '${response.ai.text}'}
```

```yaml
# vibranium.config.yaml
ai:
  prices:
    acme-large: {input: 2, output: 8}                    # a model the built-in table lacks
    gpt-4o-mini: {input: 0.15, output: 0.6, cachedInput: 0.075}   # your own rates win
```

| `ai.prices.<model>` | Type | Price, USD per 1M tokens |
| --- | --- | --- |
| `input` | number | A fresh input token; required (V1005) |
| `output` | number | An output token, reasoning included; required (V1005) |
| `cachedInput` | number | An input token read from the cache; `input` when unset |
| `cacheWrite` | number | An input token written to the cache; `input` when unset |

A price that is not a number of at least 0 is V2302.

#### Talking in turns: `loop` and `tools`

`loop` on a `call` (a step, an action or a test with `call`) talks with the api's model in turns (D1350): vc sends the request, answers each tool the model calls from `tools`, appends the model's turn and the results to the request and sends again, until the model answers without calling a tool, `until` holds, or `max` model calls were made (D1351). The request body's own `tools` tells the model what it may call; the `tools:` key says how vc answers each call. Each later request is the one before with the model's turn and the tool results appended in the format's own shape (D1353, D1354); nothing is re-rendered, and every send runs the whole pipeline (auth, hooks, retry).

| `loop` key | Type | Default | Purpose |
| --- | --- | --- | --- |
| `max` | integer, 1 to 100 | `10` | Most calls to the model in this conversation, the first included; outside the range is V2302 |
| `until` | checks, as `expect` | none | Judged after each model turn against that turn's response; when they hold, the loop stops without running that turn's tools. `scores` here is V2213: a conversation's scores are judged once, in the call's `expect` |
| `user` | map | none | A simulated user (D1371): `api` (required, literal: a template is V2302, an unknown api V2003), `scenario` (required, a template rendered in the call's scope), `turns` (1 to 50, default 5) and `stop` (default `###STOP###`; empty is V2302). See The simulated user below |

| `tools` entry | Purpose |
| --- | --- |
| `<name>: <text, list or {$file: …}>` | Shorthand for `{result: …}` |
| `result` | The same result on every call: a value, a template over `tool` and the step's roots, or `{$file: …}`, a JSON or YAML file read at `vc check` (V2004 when it is missing) |
| `results` | One result per call of this tool, in order; the last repeats |
| `call` | A project api (literal: a template is V2302, an unknown api V2003), run with `tool` bound; `vars` beside it sets its vars and `result` is rendered over its response, `${response.body}` when left out |
| `error` | The model gets an error result with this text |

- `tools` goes on a looped call, on its api, and on the api file; a call's entries replace its api's, and an api's its file's, by name (D1357). On a call without `loop` it is V2211, with a certain fix that adds `loop: {max: 10}`; beside a test's `steps`, `loop` and `tools` are V2211 as `poll` is, and on a `test:`, `script` or `command` action V2213.
- The `tool` root (D1358) holds `name`, `id`, `args`, `turn`, `index` and `calls`, and exists only inside a `tools` entry; elsewhere it is V2105.
- V2224, the loop does not fit: the api has no `ai` block, its format cannot converse (`custom`, `openai-embeddings`), its body is not JSON (text, `$file`, `$base64`), or a model score names it; `loop` beside `cache` (the certain fix removes `cache`); an entry with none or two of `result`, `results`, `call` and `error` (`result` goes beside `call` only), or `vars` without `call`; a name a model cannot call (`^[A-Za-z0-9_-]{1,64}$`); more than 64 entries; a written or `$file` result over 256 KiB; a `call:` naming the looped api, an api a model score names, or an `sse` or `websocket` api. A key of an entry that is none of these is V1004, whose help says that a map result goes under `result:`. `loop` beside `poll` is V2214, with a fix that removes `poll`.
- The host rule (D1367): a var a `call:` tool's `vars` sets from `tool` may not be read by the called api's `baseUrl`, the part of its `path` before the first `/`, its or its file's `auth`, or the auth definition they name (V2224): the model's arguments go only where they are encoded, as path segments, query values and the body (D278).
- A `call:` tool (D1359) runs its api as a step of the looped call would, with `tool` bound: its auth, hooks, `retry`, `timeout` and checks apply, its exchanges show under the looped step, and a cleanup its api registers runs when the test ends; what its api or entry saves is dropped, so nothing the model chose becomes a var. When its checks hold, `result` renders over its response (`${response.body}` by default) and goes to the model; when they fail (a status its `expect` does not allow, the default `2xx` included) or it cannot be sent, the model gets an error result naming the failure and the run warns V5155; the step goes on either way.
- A `call:` tool goes through the agents policy (D849, D1375): one whose api reads is sent under any profile; one that changes or deletes is sent only when every active profile's `agents.call` allows that effect (`ask` refuses, as a run cannot wait for a person; a profile without `agents` denies). A refused call is never sent: the model gets an error result saying the profile does not allow it, and the run warns V5155 naming the tool, the api and the rule. `vc check` warns V4027 when no profile in the config allows it, and when the request's literal `tools` declares a tool no entry answers or an entry answers a tool no declaration names (the declarations are read at `/tools/*/function/name` for `openai-chat`, `/tools/*/name` for `openai-responses` and `anthropic`, `/tools/*/functionDeclarations/*/name` for `gemini`; a templated list is not read).
- On a call without `loop`, an `expect.ai` path or a `${response.ai…}` read under `loop` or `turns` is V2213: only a conversation has them (D1355).
- What a looped call gives (D1355): `response` is the last turn's, but `response.ai` covers the conversation. `text`, `finishReason` and `model` are the last answer's; `toolCalls` holds every call, each with `turn`, `result` and `error` (a call the conversation stopped before running has the error `not run: the conversation stopped (<why>)`); `usage` sums each count over the turns, null where no turn sent it; `cost` is the sum, null when any turn's is; `contexts` gathers every turn's; `messages` is the whole history, the model's last turn included; `turns[i]` has each turn's `text`, `toolCalls`, `finishReason`, `model`, `usage`, `cost` and `timing` (`total`, `firstToken`, in ms); and `loop` has `stopped` (`answered`, `until`, `max` or `error`), `elapsed` (ms) and `user`. Inside `until`, `${response.ai…}` is that turn's own answer.
- At `max` with the model still calling tools, the step fails with V5153 naming the tools (D1352): a default `expect.ai.loop.stopped: {$ne: max}` check, which any `expect.ai` check of your own on `loop.stopped` replaces. A turn that fails (a status outside 2xx, an answer the format cannot read, a stream check that fails) stops the loop with `error`, and the call's checks report why.
- The model's mistakes do not fail the step (D1360): a tool no entry answers, arguments that are not a JSON object or are over 64 KiB, and a `${tool.args.…}` that is missing each give the model an error result (`{"error": "…"}`) and warn V5154; a result that does not render or is over 256 KiB gives an error result and warns V5155. More than 32 calls in a turn, more than 256 in the conversation, or a next request over 8 MiB fail the step with V5156 (D1366).
- Each model turn is one `ai` call in a `vc load` report and in the summaries, under the looped api (D1363–D1365); the transcript is reported as a `Conversed` event, masked, after the call's exchanges and before its checks (D1368), one per iteration under `repeat` or `forEach` (D1385). Masking covers the words the model chose as well as its texts, arguments and results: a tool call's name and a turn's model and finish reason (D1386). A stored run's conversations and summaries reach the web UI through `GetRun` (D1387).

##### The simulated user

`loop.user` names a second api that plays the user (D1371). The call's own request is the opening message, so a conversation always starts the same way. After each model answer that calls no tool, vc asks the user api for the next message and sends it to the model; the conversation ends with `stopped: user` when a reply holds the `stop` word (the reply is not sent to the model), and with `stopped: turns` once the model has answered the `turns`-th user message. Neither fails the step; only `max` does.

- The user api is asked as a model score's api is (D1234): in its own scope, reading none of the test's vars, through the pipeline with its own auth, retry and pricing. Its request reads `prompt`: `prompt.system` is a fixed text that wraps the scenario and the opening in tags ending in a nonce and asks for only the next message or the stop word; `prompt.turns` is the conversation from the user's side, roles flipped, starting with the model's first answer (each wrapped in an `<assistant-…>` tag; tool calls left out); `prompt.messages` is the system text then the turns, in the chat completions shape. `openai-chat` and `anthropic` apis take `${prompt.messages}`, or `${prompt.system}` with `${prompt.turns}`; a Gemini user goes through Gemini's OpenAI-compatible endpoint. The scenario, the opening and every model answer pass the run's redactor before the user api sees them, and the reply is trimmed before it is checked for `stop`. An empty, failed or unreadable reply fails the step with V5156 (D1391).
- `vc check` holds the user api to a model api's rules (V2219): an `ai` block whose format reads text (not `openai-embeddings`), a request that reads `prompt`, and no `expect`, `save`, `cleanup`, `poll`, `stream` or `cache`. A step or test that calls it is V2221, and a loop that talks with it is V2224. A `max` below `turns + 1` cannot hold the opening and every user turn (V4027), and a load mix test that reaches a `loop.user` is V2213 (D1365).
- Its calls draw on their own budget, `ai.budget.users` (`calls`, default 2000, and `cost`), apart from the judges' (D1372): a conversation books its `turns` before its first ask, gives back the turns it did not use when it ends, and fails with V5156 when the booking is refused.

```yaml
# services/support/refund.test.yaml
tests:
  - id: refundsABrokenKettle
    name: Refunds a broken kettle without asking twice
    call: support#agent
    vars: {ask: "Hi, my kettle arrived broken."}
    loop:
      max: 12
      user:
        api: users#customer
        scenario: "You are Sam. You want a refund, not a replacement. Give order 4411 only when asked."
        turns: 4
```

```yaml
# services/support/cancel.test.yaml
tests:
  - id: cancelsUnshippedOrder
    name: Cancels an order that has not shipped
    call: support#agent
    vars: {ask: "Cancel order 4411 if it has not shipped."}
    loop: {max: 8}
    tools:
      lookupOrder: {$file: tools/order-4411.json}
      cancelOrder:
        call: orders#cancel
        vars: {orderId: "${tool.args.orderId}"}
        result: {status: "${response.status}"}
      searchPolicy: Refunds reach the card in 5 to 7 working days.
```

### Request body

| You write | Sent as | Default `content-type` |
| --- | --- | --- |
| no `body` key | empty | none |
| nested YAML, or pasted JSON | JSON | `application/json` |
| a string | the text as written | `text/plain` |
| one `${…}` that renders to a map or list (`body: ${var.payload}`) | JSON; a map under a form or multipart `content-type` is encoded as in the rows below. A body that is one template is `application/json`, not `text/plain` (D888) | `application/json` |
| `$file: path` | the file's bytes, any file, binary included (D272). The path is literal (a `${…}` in it is V5111), relative to the file that names it (a leading `/` is the project root, D875), and checked by `vc check` (V2004); the file is read before the run, only when the run can send it. Inside a JSON body a `$file` map is sent as written | by extension: `json` `application/json`, `csv` `text/csv`, `txt` `text/plain`, `xml` `application/xml`, `html`/`htm` `text/html`, `yaml`/`yml` `application/yaml`, `png` `image/png`, `jpg`/`jpeg` `image/jpeg`, `gif` `image/gif`, `pdf` `application/pdf`, `zip` `application/zip`; any other `application/octet-stream` |
| `$base64: …` | the decoded bytes | `application/octet-stream` |
| `$extend: <object>` plus changes | the object with your changes (see below) | `application/json` |
| a map with `content-type: application/x-www-form-urlencoded` | URL-encoded form (D273): a space as `+`, a list repeats its key, a null is left out; a nested object or list is V5111. The media type is matched without its parameters or case | the header as written |
| a map with `content-type: multipart/form-data` | multipart (D274, RFC 7578), one part per field: text as UTF-8 with no part type; a `{$file: path}` value as a file part with the file's name and its extension's type; another map or a list of lists as an `application/json` part. A list repeats the part; a null is left out. A part's `$file` path must be written literally in the body: a `${…}` in it, or a `$file` map that arrives through `${…}`, is V5111. The boundary is the header's `boundary=` if it names one (1 to 70 RFC 2046 characters, not ending in a space, found in no part; else V5111), else `vc-` and 24 hex characters from the run's seeded random source | the header as written, with `; boundary=…` added when it names none |

```yaml
# services/users/users.api.yaml
name: User accounts service
baseUrl: ${var.usersUrl}/api/v1
auth: shopOauth
source:
  openapi: https://users.staging.shop.example/v3/api-docs

apis:
  - id: create
    name: Create a user
    method: POST
    path: /users
    vars:
      name: ${fake.person.fullName}
      email: ${fake.internet.email}
      role: member
    body:
      name: ${var.name}
      email: ${var.email}
      role: ${var.role}
    expect:
      status: 201
    save:
      userId: ${response.body.id}
    cleanup:
      call: delete
      vars:
        userId: ${response.body.id}

  - id: get
    name: Get a user
    path: /users/${var.userId}

  - id: delete
    name: Delete a user
    method: DELETE
    path: /users/${var.userId}
    expect:
      status: [200, 204, 404]

  - id: importCsv
    name: Import users from CSV
    method: POST
    path: /users/import
    headers:
      content-type: text/csv
    body:
      $file: ../../fixtures/users.csv

  - id: uploadAvatar
    name: Upload an avatar image
    method: PUT
    path: /users/${var.userId}/avatar
    headers:
      content-type: multipart/form-data
    body:
      file:
        $file: ../../fixtures/avatar.png
      caption: Profile photo
    beforeRequest:
      - script: ../../hooks/sign.ts#addUploadSignature
```

JSON pasted as is works too:

```yaml
  - id: rename
    method: PATCH
    path: /users/${var.userId}
    body: {"name": "${var.name}", "tags": ["renamed"]}
```

OpenAPI import and sync (`vc import openapi`, `vc sync users`) are described in the Vibranium v2 CLI and Developer Workflow doc. In short: the spec can be a URL or a file, JSON or YAML (Swagger 2.0 is converted). Every import and sync saves a snapshot to `openapi/<fileId>.yaml`, which you commit; sync uses it as the merge base. Sync updates `method`, `path`, each `query` entry and the `content-type` header, and never touches IDs, names, `body`, `expect`, `save`, `cleanup`, hooks or defaults you wrote. Conflicts are reported instead of overwritten, and an operation removed from the spec leaves its api in place with `deprecated: true`.

### Reusing a payload with changes

`$extend` starts a map from an existing object, usually a response body or a saved value, and the keys beside it change it. Maps merge deeply, so `shipping.city` changes one field and keeps the rest of `shipping`; lists and plain values are replaced whole; `null` sets a field to null. `$remove` lists paths to drop, such as server-generated fields. Both work in any map value: a body, a var, a saved object. The base must be a template that renders an object: a written value is V2302, a `$remove` without `$extend` is V2211, and a base that renders anything else fails the action (V5111).

`body` on a test, step or action replaces the api's body for that one call. Use it when a test needs a body the api's vars cannot express, as here:

```yaml
  - id: reordersToNewCity
    name: Re-placing an order with a new city keeps every item
    steps:
      - id: original
        call: orders#get
        vars:
          orderId: ord_existing
      - call: orders#place
        body:
          $extend: ${step.original.body}
          shipping:
            city: Pune
          $remove: [id, status, createdAt, total, shipping.geo]
        expect:
          status: 201
          cel:
            same items: response.body.items == step.original.body.items
```

If a value arrives as text but you need it as JSON, or the other way round, convert it with a pipe (see Converting types with pipes): `$extend: ${response.body.payload | fromJson}`.

### Cleanup on an api

An api that creates something says once how to undo it. Every call answered with the success status (2xx; 101 for websocket) registers its cleanup, whatever its `expect.status` says (D387); a save on any other status registers none, with no warning. Each cleanup's `vars` resolve at that moment against that call's `response`, so ten creates register ten deletes. Registered cleanups run in reverse order of creation when the block that made the call ends. `cleanup: false` on a `call` step or action skips its cleanup, on a `test:` action too; a test's own `call` always cleans up, so write it as a step to keep what it made (D866; `keep: true` is the old spelling, V1019).

| The call was made in | Its cleanup runs |
| --- | --- |
| a test's steps, `before` or `beforeEach` | after the test's `after` and `afterEach`, whether the test passed or not |
| the file's `beforeAll` | after the file's `afterAll` |
| the config's `beforeRun` | after `afterRun` |
| an action with `cache` | when the cache entry expires, when a fresh result replaces it (at the end of that run), or on `vc cache clear`; not at the end of the run that made it |

Cleanups also run after Ctrl-C. A failed cleanup is reported but does not change test results; the cleanup call itself never registers a cleanup.

### Which base URL and auth a call uses

Every api takes its base URL and auth from its own file, so one test can call several services and each request goes to the right host with the right credentials. In a test that calls `users#create` and then `orders#place`, the first request goes to `${var.usersUrl}` with the users file's auth and the second to `${var.ordersUrl}` with the orders file's auth, without the test saying anything.

An api can override its file's `auth`, and a test, step or action can override it again with `auth:` for one call, for example to act as a different user. The base URL changes only through vars: to point one call elsewhere, set the var its file's `baseUrl` uses in that call's `vars` (`usersUrl: http://localhost:9000`).

## Tests

A test calls an api (or several, as steps) and states what it expects; it passes only if every check passes.

File-level keys of a test file:

| Key | Type | Purpose |
| --- | --- | --- |
| `name` | text | Shown in reports: after the file ID in the HTML report's file list (`users.crud — Crud`), as CTRF's `extra.fileName` on each test and as a `name` property of the JUnit testsuite |
| `tags` | list | Added to every test in the file. A tag whose first word is a known namespace (`owasp`, `atlas`, `nist600`, `ailuminate`) names an id of it, `owasp-llm01`; another id is V4028 (D1450) |
| `vars` | map | File-level vars |
| `profiles` | list | Per-profile overrides of the file's `vars` |
| `beforeAll`, `afterAll` | lists of actions | Run once for the file, around all its tests (see Lifecycle blocks) |
| `beforeEach`, `afterEach` | lists of actions | Run around every test instance in the file |
| `tests` | list | The tests |
| `skip` | a reason, or reason and until | Skip every test in the file (see Skipping) |
| `allowFailure` | a reason, reason and until, or `false` | Every test in the file may fail without failing the run (see Allowing a failure) |

Each item in `tests`:

| Key | Type | Default | Purpose |
| --- | --- | --- | --- |
| `id` | camelCase, required | — | Reference, e.g. `users.crud#getsCreatedUser` |
| `name` | text | `id` | Shown in reports: after the test's label in the console and the HTML report (`users.crud#listsUsers — Lists every user`), as `name` in the json `testFinished` event, as CTRF's `extra.name` and as a `name` property of the JUnit testcase. CTRF and JUnit keep the label as the test's name |
| `tags` | list | — | Added to the file's tags |
| `before`, `after` | lists of actions | — | Run around this test only, inside `beforeEach` and `afterEach` |
| `call` | api ID | one of `call` or `steps` | The api to call |
| `steps` | list of actions | — | Several actions in order (see Actions); usually `call`s, each with its own `id`, `vars`, `expect`, `save` |
| `defaults` | `auth`, `headers`, `query`, `expect` | — | Only with `steps` (V2211 otherwise): what every `call` step starts from (D851). Not the config's `defaults`: `timeout` and `retry` are not keys here (V1004, with a help line saying where they go; D919) |
| `vars` | map | — | Values for this test and its call; each is evaluated once per test instance. They win over an `examples` column of the same name (V4019) |
| `auth` | auth ID, `none`, or `use` + `vars` | the api's | Call as a different identity (a test with `call`; with `steps` it goes in `defaults` or on a step) |
| `headers`, `query` | maps of templates | — | Merged over the api's headers and query |
| `body` | as an api's `body` | the api's | Replaces the api's body for this test |
| `exchange` | as an api's `exchange` | the api's | Replaces the api's exchange whole for this test (D417) |
| `expect` | checks | the api's `expect` | Merged with the api's checks (see Checks and matchers) |
| `save` | map of templates over `response` | — | Name values for later steps, `after` and `afterEach`; on a test with `call` only (beside `steps` it is V2211; write it on a step) |
| `poll` | `until`, `every`, `timeout` | none: all three are required (D156) | Re-send until `until` (checks) holds, then check `expect`. Only the last exchange is reported, also when the poll gives up (V5104) |
| `loop`, `tools` | `max`, `until`; tools by name | none | Talk with the api's model in turns, answering its tool calls (a test with `call`; see Talking in turns) |
| `examples` | list of maps, `$file`, or one template giving a list of maps | — | One test instance per row; values in `${example.*}`; each column is also a var, one scope level below the test's `vars` (D850), so a test var of the same name hides it (V4019, with a suggested fix that deletes the test var when it just repeats `${example.<same>}`). A row's `name` labels its instance, and is also a column like any other (`users.pages#listsEachPage › first page`), inline, from a template or from a `$file`; a row without one is labelled by its number (`[row 2]`), and rows of one test sharing a `name` carry both (`› Bob [row 3]`). A row's `name` goes through the run's redactor first, a `vc load` run's too, so one holding a secret's value reads `› ••••`. A `$file` row's `name` is its `name` column. The history keeps each label as the run printed it. `vc plan`, which never loads secrets and never shows a value drawn from the environment, shows only names written inline in the test file, masked by `redact.rules` (a `script` rule masks the whole name), and rows from a `$file`, a dataset or a template by number (D316). A template is read once before the run, from `var`, `env` and `dataset` only. A run skips a test given no rows, with a warning. Rows that are known (inline, a dataset or a `$file`) name the columns `vc check` holds `${example.…}` and the vars to; an empty list names none yet, so it is not checked (D1497) |
| `repeat` | integer, at least 1 | `1` | Run the whole test this many times, each reported as its own instance and labelled `[repeat n]`, the same as with `vc run --repeat`; with `examples` every row runs that many times (rows × repeat, rows outermost), as `--repeat` does to an `examples` test (D915); a test has no `forEach`. `${iteration.count}` follows `--repeat` too |
| `retry` | a count, or `max` and `delay` | `defaults.retry` | Re-run the whole test instance after a failure, up to `max` more times (`retry: 2` is `retry: {max: 2}`), cleanups included; a pass after a failure is reported as flaky (D126, D862). `attempts` is the old name for `max`, V1019. A failure that repeats across attempts is shown once, under the attempts it happened in (`attempts 1, 2 and 3 of 3:`) |
| `timeout` | duration | none | Limit on the whole test, per retry attempt: there is no deadline unless one is set, and each request still has its own (`defaults.timeout`, the api's or the call's `timeout`). The run output says which limit expired: `request timeout 5s (api users#get, attempt 2/3)`, `poll timeout 30s` or `test timeout 60s` (D848). `after` and `afterEach` actions are outside it: each is limited only by its own `timeout`, as for its kind (on a call, per attempt, so its `http.retry` and `poll` run in full; D324), else by its kind's default |
| `skip` | a reason, or reason and until | — | Skip with a reason, optionally until a date; reported as skipped (see Skipping) |
| `allowFailure` | a reason, reason and until, or `false` | the file's | Run and report the test, but a failure does not fail the run (see Allowing a failure) |
| `reuseOnly` | boolean | `false` | `true`: runs only when reused with `test:`, never on its own (D867; `standalone: false` is the old spelling, V1019) |
| `matrix` | map of var to a list of literal scalars | — | One instance per cell, crossed with the rows: each cell binds its values as test vars (D1314; see Summaries and matrices) |
| `summary` | `scores`, `overall`, metrics, `cluster`, `baseline` | measured when `matrix` is set | Run-level reducers over the test's scores, gated where a matcher is written (D1300; see Summaries and matrices) |

With `steps`, `defaults` holds what every `call` step starts from (D851): `auth`, `headers`, `query` and `expect`. A step's own `auth` replaces the default, its `headers` and `query` merge over it by name, and its `expect` merges with it and with the api's (D123). `test:`, `script` and `command` steps take none; a `test:` step runs the reused test as written (D270). `body`, `poll`, `exchange` and `save` are written on the step that needs them: beside `steps` they are V2211, and so is `defaults` on a test without `steps`. The four defaults written beside `steps` (the old spelling) are V1019, and the fix moves them into `defaults`. This is the test's `defaults`; the config's `defaults` (timeout, retry, headers) are a different block.

```yaml
  - id: renamesUser
    name: A renamed user reads back with the new name
    defaults:
      headers:
        x-request-source: vibranium-tests
      expect:
        headers:
          content-type:
            $contains: json
    steps:
      - call: users#create
      - call: users#rename
        vars:
          name: Ada Lovelace
      - call: users#get
        expect:
          body:
            match:
              name: Ada Lovelace
        save:
          finalName: ${response.body.name}
```

Every step sends `x-request-source` and checks the `content-type`; only the last step checks the name, and `finalName` comes from `users#get`.

Retries and statuses (D126): `retry` on a test re-runs the whole test instance, with its cleanups run between attempts. A pass after a failure is reported as **flaky**, and so is a pass after a step's own `retry` (D862). The label counts tries: a step that passed on its third try is `flaky (3 attempts)`, and the instance's `attempts` is the most of its own and any step's (D976). A **blocked** instance is never retried. Retrying a single request on a 5xx or a timeout is a transport setting, `http.retry` (D143, off by default), not a test retry; both are called retry because that is the word everyone knows (D845). Every test instance ends as passed, failed, blocked, skipped, flaky or allowed to fail.

Two words mean several things here, and each says which in the output (D845, D848, D929):

| Word | Written on | Limits |
| --- | --- | --- |
| `timeout` | `defaults`, an api, a `call` step or action, a flow request | one request attempt; each `http.retry` attempt and each poll request gets it again |
| `timeout` | a `poll` | the whole wait for `until` |
| `timeout` | a test (with `call` or `steps`), a `test:` action | the whole test or action, per retry attempt; no deadline unless it is set |
| `timeout` | a `command` action | the process (`command timeout 300ms: \`sh\` did not finish`); a `script` action's `timeout` is its run budget |
| `within` | a `command`'s `background` | the wait until the program is ready (`background \`./serve\` not ready within 30s`); 60s when not written |
| `retry` | `http.retry` (config or api) | one request, on a transport failure or a listed status |
| `retry` | a test, an action, `defaults.retry` | the whole test instance or action, after a failure |

A request that times out reports `request timeout 5s (api users#get, attempt 2/3)`, a poll `poll timeout 30s` and a test `test timeout 60s`.

Order of work: the file's `beforeAll` runs once, before any of its selected tests starts (D122). Then, for each test instance: `beforeEach` → `before` → the call or steps (each: request, the api's `expect` merged with the test's and the step's, `poll`, `save`, cleanup registered) → `after` → `afterEach` → registered cleanups, newest first → record. `after` and `afterEach` run even when something before them failed. After the file's last test: `afterAll`, then the file's cleanups.

```yaml
# services/users/crud.test.yaml
name: User accounts
tags: [users, smoke]

tests:
  - id: createsMember
    name: Creates a member account
    call: users#create
    expect:
      body:
        match:
          role: member

  - id: getsCreatedUser
    name: Returns the user that was just created
    before:
      - call: users#create
    repeat: 5
    call: users#get
    expect:
      status: 200
      body:
        schema:
          $file: ../../schemas/user.json
        match:
          id: ${var.userId}
          email:
            $endsWith: "@example.com"
      timing:
        total:
          $lt: 500ms

  - id: rejectsBadEmail
    name: Rejects malformed email addresses
    examples:
      - email: no-at-sign
      - email: ""
    call: users#create
    expect:
      status: 400
      cel:
        names the email field: response.body.errors.exists(e, e.field == 'email')

  - id: exportFinishes
    name: A user export completes within two minutes
    steps:
      - id: start
        call: users#startExport
        save:
          jobId: ${response.body.jobId}
      - id: wait
        call: users#exportStatus
        poll:
          until:
            body:
              match:
                state: done
          every: 2s
          timeout: 2m
        expect:
          body:
            match:
              rows:
                $gt: 0
```

Notes on the example: `users#create` saves `userId` and declares its own cleanup, so no test here has to delete anything. `getsCreatedUser` creates a fresh user in `before` for each of its five instances and reads it as `${var.userId}`. `rejectsBadEmail` replaces the api's `status: 201` with `400` simply by stating it; a 400 creates nothing, so no cleanup is registered, and the api's `save` is skipped because 400 is not the api's success status, which is its `saveOn` default (D191, D856). The error body needs no `id` for the test to pass.

### Skipping

`skip` parks a test, or a whole file when written at the top of the file, like JUnit's `@Disabled`. A reason is required and shows in every report, where the test is counted as **skipped**; `until` is optional and is a date written `YYYY-MM-DD` (UTC); after that day the test runs again and `vc check` warns that the skip expired (V3104). A skipped file's `beforeAll` and `afterAll` don't run. `vc run --include-skipped` runs skipped tests anyway; `vc skip` and `vc unskip` edit the YAML for you.

```yaml
  - id: appliesCoupon
    skip:
      reason: "coupon service flaky on staging, see #212"
      until: 2026-11-15
```

### Allowing a failure

`allowFailure` keeps a known failure from failing the run while it is still worth running, like GitLab CI's `allow_failure`. It is a reason, or a map with the same shape as `skip`: a required `reason` and an optional `until` date (`YYYY-MM-DD`, UTC). A bare `true` records no reason, so it is V3105, with a suggested fix that asks for one (D865); the JSON schemas offer only a reason, a map and `false`, never `true` (D912). Reports, JSON and the proto carry the reason as `reason` (the old `skipReason` still reads). Written at the top of a file it covers every test in the file; a test's own `allowFailure` wins over the file's, and a test's `allowFailure: false` turns the file's off for that test. The test still runs and is reported. When it fails (after its `retry`), it ends as **allowed to fail** (`allowedFailure`, shown as ⚠ with the reason), is counted apart in the summary (`1 allowed to fail`), in CTRF (`other`) and in JUnit (a skipped case whose message gives the reason and the failure), and does not change the exit code. A test that passes, or is blocked by a setup, is reported as usual. After `until`, the setting is ignored, so a failure fails the run again, and `vc check` warns that it expired (V4008); an expired test-level setting falls back to the file's. `vc run --strict` treats every allowed failure as a failure (D248).

```yaml
allowFailure: {reason: "payments sandbox is down, see #340", until: 2026-12-01}
tests:
  - id: refundsOrder
    call: payments#refund
  - id: listsRefunds
    call: payments#list
    allowFailure: refund listing is flaky, see #341
```

## Lifecycle blocks

Lifecycle blocks prepare data and tidy up around tests, like JUnit's `@BeforeAll` and `@BeforeEach`. Each block is a list of actions, and where the block sits decides when it runs and how long what it creates lives. There is no separate scope setting.

| Block | Written in | Runs | What it creates lives until |
| --- | --- | --- | --- |
| `beforeRun`, `afterRun` | `vibranium.config.yaml` | once per run, when any test is selected: before any test starts, after the last (D122) | the end of the run, or the cache expiry |
| `beforeAll`, `afterAll` | a test file | once per file, when one of its tests is selected: before any of them starts, after the last (D122) | the end of the file |
| `beforeEach`, `afterEach` | a test file | around every test instance in the file, including each `repeat` and `examples` row | the end of that test instance |
| `before`, `after` | a test | around that test's instances, inside `beforeEach` and `afterEach` | the end of that test instance |

### Actions

An action is one entry in a lifecycle block or in a test's `steps`. Most actions call an api: the api already knows its URL, auth, body, checks, saved values and cleanup, so a block only says which api to call and with which values.

| Action | Does | Use it for |
| --- | --- | --- |
| `call: <api>` | Calls an api with its base URL, auth, checks, saves and cleanup | Almost everything |
| `test: <test>` | Runs another test as written: its calls in order, each with its api's checks and that test's own test-level `expect` (D270) | A multi-step flow that already exists as a test (see Reusing a multi-step flow) |
| `script: path#export` | Runs a function from a code file | Work no api does: seeding a database, reading a mailbox; it may return an object whose fields are saved |
| `command: <shell command>` | Runs a command through `sh -c` (`cmd /C` on Windows) in the project root; a non-zero exit fails the action (V5110) unless the step checks `exitCode`, and its output is attached to the report (details below). Its `expect` checks `exitCode`, `stdout`, `stderr` and `cel`, and its `save` reads `${command.exitCode}`, `${command.stdout}` and `${command.stderr}` (D1149). The map form (D1149) takes exactly one of `run` (the same shell line) or `args` (a list: the program, then its arguments, run with no shell, each rendered value one argument), plus `dir`, the folder it runs in, relative to the project root (a literal one that leaves the project is V2212; a rendered one, or one that leads out through a link, V5140 at run time), and `env`, a map of variables added for this step only, and `background` (below), which leaves the program running once it is ready | Starting services, `docker compose up -d --wait`, `{args: [git, rev-parse, HEAD], dir: services/app}`, `{run: ./serve, background: {ready: {port: 8080}}}` |

**`command:` safety (D181).** The text you write runs as written; each `${…}` in it is quoted. On unix every rendered value becomes one POSIX word in single quotes (a `'` inside is written `'\''`), so `--set "vars.word=it's; touch x"` echoes that text and runs nothing else. On Windows a value is wrapped in double quotes, and a value holding any of `& | < > ^ % ! " ( )` or a newline fails the action with V5111 before anything runs; pass such a value through an environment variable instead. `args` skips all of this: no shell runs, so each rendered value reaches the program as one argument, as it is, on every system; only a Windows batch file (`.bat`, `.cmd`), which Windows runs through `cmd`, still refuses those characters in its arguments (V5111). The child's environment is the process environment, plus the `.env` lines the process does not set, plus `VC_VAR_<name>` (and the old `VIB_VAR_<name>`) for each config var, plus the step's own `env`, which wins over them all; it is never logged, and an `env` value drawn from a `${secret.…}` (whatever pipes follow) is hidden from the report and the console like the secret itself. A `dir` is joined to the project root; one that is absolute or climbs above the root with `..` runs nothing, and neither does one inside it that leads out through a link (both links resolved before the check). The folder of the running `vc` goes on the end of its `PATH` when it is not there yet, so `vc …` in a line finds the running vc even when vc was started by its path; a `vc` already on `PATH` is still the one found. It keeps the last 64 KiB of stdout and of stderr, both passing through the redactor on their way to the report, and a V5110 failure shows the exit code and the last 20 lines.

**`command:` results (D1149).** With no `exitCode` check, a nonzero exit fails the step with V5110 as above, and its other checks are not evaluated. With one, the checks decide: `exitCode: 3` passes on `exit 3`, and a check that does not hold is V5101. The step's `expect` takes `exitCode`, `stdout`, `stderr` and `cel` (CEL reads `command.*` there too); any other check, such as `status` or `body`, is V2213, since a command has no response, and `exitCode`, `stdout` or `stderr` on a call is V2213 too. stdout and stderr are the raw text, not trimmed; `save: {version: '${command.stdout | trim}'}` trims it, and `${command.stdout | fromJson}` parses JSON, whose fields a later step reads as `${var.<name>.<field>}`. A later step reads a command's output only through `save`; there is no `${step.<id>.stdout}`. The saves run only when every check holds, and a timeout (V5104) runs no check and saves nothing. A check's message passes through the redactor, so a secret the command prints is masked there; a saved value is kept as it is, as a call's saves are. The limit is the action's own `timeout`, else `defaults.timeout` (30 s when unset); past it the whole process group is killed (unix) and the action fails with V5104. Ctrl-C ends the command the same way. The action ends when the command exits: a process it leaves in the background (`./server &`) keeps running while vc runs, and what that process writes after the command's exit (and a further 200 ms) is discarded. Once vc exits, such a process ends at its next write to that output; one that must outlive vc should send its output elsewhere (`./server > server.log 2>&1 &`). To run a server for the tests, write `background` instead.

**Background commands (D1149).** `background: {ready: {port|url|log}, within}` in the map form starts the program and leaves it running: the step waits until it is ready, then passes, and the cleanup of the block or test that holds the step stops it (newest first, like any cleanup, and on Ctrl-C too). `ready` takes exactly one kind (else V2201): `port` (a number or a template), ready once something listens on that localhost port; `url`, an absolute http or https url, ready once a `GET` through the run's transport answers 2xx; `log`, a text, ready once it appears in the program's stdout or stderr (case counts). A `port` that is not 1 to 65535, or a `url` that is not an absolute http or https one, fails the step with V5111 before anything starts. The step looks every 100 ms. `within` is the longest it waits (60s when not written); a look that hangs is cut off 5 s after it. A program not ready within it is stopped at once and the step fails with V5104; one that exits before it is ready fails with V5110, whatever its code. Both show the last lines it wrote, through the redactor, and register no cleanup. The stop sends `SIGTERM` to the process group, waits 5 s, then kills the group (Windows ends the tree at once); a stop that fails is a V5107 warning. A ready program is stopped even under `cleanup: false`, and no program outlives the run. `retry`, `repeat`, `forEach`, `expect` and `save` do not apply to a background step (V2213): it runs once and has no result; a later step checks the server through its calls.

```yaml
beforeAll:
  - command:
      args: [node, server.js]
      env: {PORT: '8080'}
      background: {ready: {url: 'http://localhost:8080/health'}, within: 20s}
```

`call` actions also take `id`, `vars`, `auth`, `headers`, `query`, `body`, `expect`, `save`, `poll`, `exchange`, `loop`, `tools`, `retry`, `timeout`, `cleanup`, `cache` and the loop keys `repeat`, `forEach` and `parallel`, each meaning the same as on a test; `cleanup: false` keeps what the call made. A `test:` action runs the reused test as written (D270), so it takes `id`, `vars`, `retry`, `cleanup`, `cache`, `timeout`, `saves` and the loop keys, and the request keys (`headers`, `expect`, `auth`, `query`, `body`, `poll`, `exchange`, `loop`, `tools`) and `save` are V2213: set them in the reused test or in a step of the test that holds the action (D851), and declare what it saves with `saves:`. `script` and `command` take `id`, `vars`, `timeout`, `retry` and the same loop keys, and `command` also takes `expect` and `save` (D1149; a `command` map's own keys are `run`, `args`, `dir`, `env` and `background`; any other is V1004; a background `command` takes neither `expect`, `save`, `retry`, `repeat` nor `forEach`, V2213); the request keys, `cleanup` and `cache` are V2213 on both, and so are `expect` and `save` on a `script` and `saves` on a `command` (one table, `link/action_keys`, D937). A loop runs any action kind once per turn. `timeout` on an action is that action's own limit (D192): a `command`'s process timeout, a `script`'s run budget (200 ms by default), a `call`'s limit on each request attempt (it wins over the api's `timeout` and `defaults.timeout`), and a reused `test`'s limit on all its calls together (past it the call in flight fails with V5104). Without it, each kind keeps its usual limit. `script` and `test` actions may also declare `saves` (below); on a `call` or inline action it is V1004, on a `command` V2213.

In `beforeRun` and `beforeAll` every action that produces values needs an `id`, and everything it saves, including its api's `save`, is shared under that id: `${var.catalog.productIds}`. In per-test blocks and steps, saved names are plain (`${var.userId}`), as for any step. `${var.<id>.…}` reads the values an action saved under its `id` in every block, and `${step.<id>.…}` reads its response; an action `id` that equals a var name in scope is V2215 (D869).

A `script:` or `test:` action can't always be read ahead of time to see what it saves, so it may declare `saves: [name, …]` (D868; `provides` is the old spelling, V1019); `vc check` then counts those names as set when it looks for vars that are never set (V2101). A `test:` action that names a test `vc check` can resolve already declares everything that test saves (its own `save`, its api's `save`, and what its steps save), so it needs `saves` only for names it can't see, such as those a `script:` step inside it returns (D282). At run time, using a name such an action saved without declaring it is a V5108 warning (the run goes on, D186), and a name declared in `saves` that it did not save is V5109 (D128); the names a `test:` action declares by being resolved are not held to V5109, since the reused test may save some only on some paths.

```yaml
# services/orders/checkout.test.yaml (excerpt)
beforeAll:
  - id: catalog
    call: catalog#seedProducts

beforeEach:
  - call: users#create
  - call: carts#create
  - call: carts#addItem
    forEach: ${var.catalog.productIds}
    vars:
      sku: ${item}

afterAll:
  - command: ./scripts/print-order-stats.sh
```

Every test in this file gets its own buyer and cart (`${var.userId}` and `${var.cartId}`, from those apis' `save`), and both are deleted after the test by their apis' cleanups. The catalog is seeded once for the whole file.

### Shared values and concurrency

Tests run in parallel, up to `limits.concurrency`; within one test, actions and steps run in order.

- `beforeRun` and `beforeAll` run eagerly (D122). `beforeRun` runs once at the start of any run that selects at least one test, and finishes before any test starts; `beforeAll` runs only for a file with a selected test, and finishes before any test in the file starts. Each shared action runs at most once, and its saved values are computed once and shared. The file's tests then run in parallel, and `afterAll` waits for all of them. A failed check or action in `afterAll` or `afterRun` doesn't change any test's verdict, but it makes the run exit 1, and the summary adds a `teardown failed:` line naming the block (D279). So does an `afterAll` or `afterRun` action cut off before it reports, unless the run was cancelled (exit 130). The json, CTRF, JUnit and HTML reports list each failed block with its masked message, and change no count (D304). What stays lazy is reuse: cached actions and auth tokens are only fetched again when missing or expired.
- Values from `beforeRun` and `beforeAll` are shared by tests running at the same moment, so treat them as read-only. A test that changes or deletes data creates its own in `beforeEach` or `before`. `vc check` warns when a `PUT`, `PATCH` or `DELETE` call uses a shared value.
- `beforeEach` and `before` run separately for every test instance, so parallel instances never share what they create.
- If a `beforeRun` or `beforeAll` action fails after its `retry`, it is reported once, with its request, response and failed check, and every test that needs it is marked **blocked** with a link to that failure. If `beforeEach` or `before` fails, that test instance is marked blocked the same way; its `after`, `afterEach` and cleanups still run. Which tests are blocked is decided by what each test reads, and a blocked test is never retried (D122, D126). A failed `beforeRun` or `beforeAll` action also fails the run (exit 1), even when no test read what it did, and the summary names it: `setup failed: beforeAll in users.crud` (D971).
- A cycle (a test reused with `test:` that, directly or through others, reuses the first) is a compile error that prints the whole cycle.

### Loops: repeat and forEach

Any action can run several times without being written several times.

| Key | Runs the action | Available inside it |
| --- | --- | --- |
| `repeat: 10` | 10 times | `${iteration.index}` (from 1) and `${iteration.count}` |
| `forEach: <list>` | once per element of a literal list, a list-valued template (`${var.cities}`) or a `$file` with a CSV, JSON, JSON Lines or YAML list | `${item}` is the element (`${item.name}` for a row), plus `iteration` |
| `parallel: 5` | up to 5 iterations at a time; at least 1, and only with `repeat` or `forEach` (V2211) | default `1`: one after another, in order |

Write one of `repeat` and `forEach` on an action; both on one is V2214 (D863, D915).

Every name saved inside a loop collects a list, one entry per iteration in iteration order, even when iterations run in parallel. A `forEach` whose items render as an empty list runs nothing and passes, and each name the action (or its api) saves is an empty list. `${var.cities[*].id}` reads one field from every entry. Each successful iteration registers its own cleanup. If an iteration fails, the action fails once the iterations in flight finish, and the cleanups of the ones that succeeded still run.

`repeat` on a test is different: it runs the whole test that many times and reports each instance. A test with `repeat` and `examples` is not an error: every example row runs `repeat` times, so 2 rows with `repeat: 3` are 6 instances (D915).

Example: create ten cities, then a location group from their IDs.

```yaml
# services/geo/geo.api.yaml
name: Geography service
baseUrl: ${var.geoUrl}/api/v2
auth: geoApiKey

apis:
  - id: createCity
    name: Create a city
    method: POST
    path: /cities
    vars:
      cityName: ${fake.location.city}
      country: ${fake.location.countryCode}
    body:
      name: ${var.cityName}
      country: ${var.country}
    expect:
      status: 201
    cleanup:
      call: deleteCity
      vars:
        cityId: ${response.body.id}

  - id: deleteCity
    name: Delete a city
    method: DELETE
    path: /cities/${var.cityId}
    expect:
      status: [204, 404]

  - id: createLocationGroup
    name: Create a location group
    method: POST
    path: /location-groups
    vars:
      groupName: ${fake.lorem.words(2)}
    body:
      name: ${var.groupName}
      cityIds: ${var.cityIds}
    expect:
      status: 201
    cleanup:
      call: deleteLocationGroup
      vars:
        groupId: ${response.body.id}

  - id: deleteLocationGroup
    name: Delete a location group
    method: DELETE
    path: /location-groups/${var.groupId}
```

```yaml
# services/geo/groups.test.yaml
name: Location groups

tests:
  - id: groupsTenCities
    name: A location group keeps the ten cities it was created with
    steps:
      - call: geo#createCity
        repeat: 10
        parallel: 5
        save:
          cities:
            id: ${response.body.id}
            name: ${response.body.name}
            longitude: ${response.body.location.lon | number}
      - call: geo#createLocationGroup
        vars:
          cityIds: ${var.cities[*].id}
        expect:
          body:
            match:
              cityIds:
                $length: 10
          cel:
            same cities in the same order: response.body.cityIds == var.cities.map(c, c.id)
```

After the test, the group is deleted first and then the ten cities, because cleanups run newest first. To send whole objects instead of IDs, the api's body can use `cities: ${var.cities}`. To create named cities from a file instead of random ones:

```yaml
      - call: geo#createCity
        forEach: ${dataset.capitals}
        vars:
          cityName: ${item.name}
          country: ${item.country}
```

### Caching across runs

Data that is slow or rate-limited to create can outlive a run. `cache` on a `call` or `test` action (`cache: 12h` is the same as `cache: {for: 12h}`) keeps what the action saved in `.vibranium/cache.db`, per profile, and later runs reuse it instead of calling again.

| Key | Type | Purpose |
| --- | --- | --- |
| `cache.for` | duration | How long the result is reused |
| `cache.verify` | an action | Optional quick call that confirms the cached data still exists; if it fails, the action runs again (`check` is the old name, V1019) |

Rules:

- The cache key is the api (or test), the action's own resolved `vars` and the active profiles, so `users#create` with `role: admin` and with `role: member` are cached separately. Vars that read `fake.*` are left out of the key, so a fresh fake name does not defeat the cache.
- A hit returns only what the action saved; the action sends no request and nothing is checked. `cache.verify` runs first, and its call is reported (an `exchanged` event, hit or miss) before the action's own, seeing the cached values both by name and under the action's `id` (`${var.admin.userId}`); when the check fails, the action runs again, its new result replaces the entry and the old entry's cleanup runs at the end of that run, after every test, since another test may still be using what it made; it belongs to no test, so only a failure shows, as a warning. If that run is killed or interrupted a third time first, the next run cleans the old entry up when it starts, as an expired one.
- Only a result that passed is stored, and only when each cleanup it registered is its api's `cleanup`; anything else runs every time.
- A cached action's cleanup does not run at the end of the run. It runs, under the profiles the entry was made with, when the entry expires (at the start of the next run that finds it expired), when a fresh result replaces it (at the end of that run), or on `vc cache clear [id]`. A cleanup that fails is a warning, not a failure.
- The whole entry is encrypted (ChaCha20-Poly1305). The key is `VC_CACHE_KEY` (64 hex digits) when it is set, else the one the OS keychain holds, generated and stored there on first use. Where there is neither, as in most CI, the cache is off: `cache` actions run every time and the run prints warning V5113. A keychain that does not answer within 5 seconds (a locked one waiting for a prompt nobody sees) counts as neither. An entry sealed under another key, or changed on disk, reads as a miss.
- `vc run --no-cache` neither reads nor writes the cache for one run, and cleans up no expired entry; `vc cache list` shows the entries and when they expire.
- `cache` belongs in `beforeRun` and `beforeAll`. On a per-test action `vc check` warns, because every test instance would share one cached object.

```yaml
# vibranium.config.yaml (excerpt)
beforeRun:
  - id: admin
    call: users#create
    vars:
      role: admin
    cache:
      for: 12h
      verify:
        call: users#get
        vars:
          userId: ${var.admin.userId}
```

### Reusing a multi-step flow

Most blocks call apis directly. When the data takes several calls that already exist together as a test, `test:` runs that test's calls instead of repeating them. Its saved values arrive as if the calls were written in place (under the action's `id` in shared blocks), its test-level `expect` is checked as when it runs on its own (D270), and its apis' cleanups are registered as usual. A test meant only for reuse has `reuseOnly: true`, so it never runs or appears in reports on its own.

```yaml
# services/shared/flows.test.yaml
name: Reusable flows

tests:
  - id: verifiedMember
    name: Sign up, confirm the email, log in
    reuseOnly: true
    steps:
      - call: users#signUp
      - call: mail#latestCode
        vars:
          to: ${var.email}
        save:
          code: ${response.body.code}
      - call: users#confirmEmail
      - call: users#login
```

```yaml
# in any test file
beforeEach:
  - test: shared.flows#verifiedMember
```

## Checks and matchers

`expect` has one shape wherever it appears: on an api (checks that always hold), on a test, step or action, in `poll.until`, and in load thresholds. Within it every value is either a literal (equals) or a matcher.

| Key | Value | Example |
| --- | --- | --- |
| `status` | code, class (`2xx`), a list of those, or one matcher map written alone, never inside a list (V2302), with at least one matcher; a range such as `200-204` is not a status (V2303: write a list, `{$gte: 200, $lte: 204}` or a class, D938); a template such as `${example.status}` is read at run time as a written status: a code as a number or text (`201`, `"201"`), a class (`"2xx"`) or a list of them | `status: [200, 201]` |
| `statusMessage` | matcher on a `grpc` response's `grpc-message`; checked (D860) | `statusMessage: {$contains: not found}` |
| `headers.<name>` | matcher; names are case-insensitive | `content-type: {$contains: json}` |
| `trailers.<name>` | matcher on a `grpc` response's trailer; names are case-insensitive; checked (D860) | `x-request-id: {$exists: true}` |
| `body.schema` | JSON Schema, written inline as a map or as `{$file: schemas/user.json}`; a text (`schema: schemas/user.json`) is V2302, with `{$file: …}` as its fix (certain when the file exists); `vc check` compiles a schema written inline or in a named file as a run does, and one that is not a valid JSON Schema is V2312 (D307) | `schema: {$file: schemas/user.json}` |
| `body.match.<path>` | matcher at a path in the body; `$` or `$.` alone is the root, and `$.a` is `a` (V4016) | `items[*].price: {$every: {$gt: 0}}` |
| `body.equals` | the whole body, compared deeply | `equals: {"ok": true}` |
| `body.size` | matcher on body size; a bare size and `$eq`/`$ne` are read in bytes, as `$lt` is (`size: 32b`); `expect.size` is the old place, V1019 | `size: {$lt: 100kb}` |
| `timing.<phase>` | matcher on `dns`, `connect`, `tls`, `firstByte`, `download`, `total`; a phase that did not happen (a reused connection, an IP literal, plain HTTP) reads 0 ms (D275); an `ai` api streamed over `sse` adds `firstToken`, `firstAnswerToken` and `perToken`, null when they cannot be told (D1175) | `total: {$lt: 500ms}`, `firstToken: {$lt: 800ms}` |
| `cel.<label>` | CEL expression that must be true; variables are the roots available there (see Templates and references); write `response.body`, not `body` (D125, D150) | `has items: size(response.body.items) > 0` |
| `scores.<label>` | a score for a model's answer: `scorer`, `of` (what is scored), `threshold` and `weight`, plus the scorer's own keys; an entry with a `threshold` and a nonzero `weight` gates its call, any other is measured only (see Scores, D1151, D1192) | `citesPolicy: {scorer: match, mode: contains, value: refund, threshold: 1}` |
| `custom` | list of functions, `- script: path#export` | `- script: ../../hooks/checks.ts#isSorted` |
| `errors` | `[]`, `{$empty: false}`, a list of expected errors, or a matcher on them; only on a `graphql` api (else V2213, D345, D360); unwritten, errors fail the call (D855) | `errors: [{code: FORBIDDEN, path: user.secretNote}]` |
| `error` | a JSON-RPC answer's `error`, matched as `body.match` matches the body; only on a `jsonrpc` api (else V2213, D1144); unwritten, an error fails the call (V5139) | `error: {code: -32001, message: {$contains: user}}` |
| `ai` | an `ai` api's answer, `response.ai`, matched as `body.match` matches the body: a matcher at a path in it (`text`, `toolCalls[0].name`, `finishReason`, `usage.outputTokens`); only on an `http` or `sse` api (else V2213, D1173). A 2xx response that does not fit the format fails the call before it is judged (V5143) | `ai: {text: {$contains: Paris}, finishReason: stop}` |
| `rate.<metric>` | an `ai` api's output rate, `response.rate`: `outputTokens`, the output tokens a second after the first token (on a whole body, over `timing.total`), null when it cannot be told; only on an `http` or `sse` api (else V2213, D1175) | `rate: {outputTokens: {$gte: 20}}` |
| `messages` | a matcher on the list of messages a stream call received; each message check is a map of its fields (see Streams); only on an `sse`, `websocket` or streaming `grpc` api (else V2213, D380, D389) | `messages: {$none: {type: close}}` |
| `replace` | `true`: drop every inherited check and keep only the ones written here (D123) | `replace: true` |
| `exitCode` | a number or a matcher on a `command:` step's exit code, `null` when a signal ended the process; written, it decides a nonzero exit instead of V5110; only on a `command:` step (else V2213, D1149) | `exitCode: 3` |
| `stdout`, `stderr` | a text or a matcher on a `command:` step's raw output (untrimmed; the last 64 KiB); only on a `command:` step (else V2213, D1149) | `stdout: {$contains: migrated}` |

Merging (D123): checks are inherited from the api, then the test, then the step, and the more specific level wins. Each check is keyed by its kind and leaf path, such as `status`, `headers.content-type` or `body.id`; a check with the same key replaces the inherited one, and every other inherited check still applies. A `cel` check or a score with the same label replaces the inherited one of that label, whole, and a different label is added (D858, D1192); `custom` checks are only added. `replace: true` drops everything inherited. That is how a negative test expects 400 from an api whose normal result is 201.

```yaml
  - id: rejectsDuplicateEmail
    name: Rejects a second account with the same email
    call: users#create
    vars:
      email: taken@example.com
    expect:
      status: 409
      cel:
        names the email field: response.body.errors.exists(e, e.field == 'email')

  - id: reportsMaintenance
    name: Returns 503 during maintenance, whatever the body
    call: users#get
    vars:
      userId: u_existing
    expect:
      replace: true
      status: 503
```

The first test replaces the api's `status: 201` and keeps its other checks, and its CEL check is added to any the api has. The second checks only the status.

### CEL in one minute

CEL (Common Expression Language) is a small expression language from Google, also used for rules in Kubernetes, Firebase and Google Cloud. It reads like a JavaScript one-liner: `response.body.total > 0 && response.body.items.all(i, i.price > 0)`. It has no loops, network or file access, so an expression always finishes (an evaluation that loops over more than a million elements in all is stopped), cannot leak secrets, and is checked by `vc check` before the run: its syntax, every root it reads, and literal regexes. The same expression behaves the same in every SDK. Useful parts: `size(x)`, `x.all(i, …)`, `x.exists(i, …)`, `x.map(i, …)`, `x.filter(i, …)`, `x.sum()` (vc adds it: an `int` for whole numbers, otherwise a `double`), `has(response.body.field)`, `matches(s, regex)`, `timestamp(…)`, `duration(…)`. The same language computes values with `$cel` (see Templates and references). Anything longer than a line belongs in a `custom` function.

Matchers (D846). Every matcher name starts with `$`: plain keys in a map are your data, `$` keys are Vibranium's, and matchers share one `$` table with the directives (`$file`, `$cel`, `$base64`, `$extend`, `$remove`).

| Matcher | Passes when | Example |
| --- | --- | --- |
| literal | value equals it (deep for objects) | `role: admin` |
| `$eq`, `$ne` | equal, not equal; `$ne` and `$notIn` fail on a path that is missing (D857) | `{ $ne: null }` |
| `$gt`, `$gte`, `$lt`, `$lte` | numeric, duration or size comparison; two strings compare by character code (byte order), so ISO dates sort correctly; a number against a string fails | `{ $gte: 1 }` |
| `$between` | inclusive range `[low, high]` | `{ $between: [1, 10] }` |
| `$in`, `$notIn` | value is (not) one of a list | `{ $in: [active, pending] }` |
| `$type` | `string`, `number`, `integer`, `boolean`, `object`, `array`, `null` (`int`, `bool`, `list`, `map`, `str` and `float` get a suggested fix to the word, D859, D952) | `{ $type: string }` |
| `$exists` | path is present (`true`) or absent (`false`) | `{ $exists: false }` |
| `$empty` | string, array or object is empty | `{ $empty: false }` |
| `$length` | length matches a number or matcher | `{ $length: { $gte: 1 } }` |
| `$contains` | string has substring; array has element | `{ $contains: admin }` |
| `$startsWith`, `$endsWith` | string prefix or suffix | `{ $endsWith: .com }` |
| `$regex` | string matches the pattern | `{ $regex: "^[A-Z]{3}-\\d+$" }` |
| `$format` | `email`, `uuid`, `uri`, `date`, `dateTime`, `ipv4` | `{ $format: uuid }` |
| `$every`, `$some`, `$none` | applies a matcher to each element of a list | `{ $every: { $gt: 0 } }` |
| `$not` | inverts a matcher | `{ $not: { $contains: test } }` |
| `$allOf`, `$anyOf` | combines matchers | `{ $anyOf: [{ $eq: 0 }, { $gt: 10 }] }` |

Several matchers in one object must all pass: `{ $type: string, $length: 32 }`. A map with only plain keys is a literal object, compared for equality, so `payment: {type: card, last4: "4242"}` just works. A map with only `$` keys is a matcher. A map that mixes the two (`{ $gt: 1, name: x }`) is V2216. A `$` matcher below a plain map or list (`payment: {amount: {$gt: 0}}`, `{$every: {price: {$gt: 0}}}`) is V2217, with no fix: under `body.match`, name the field by its path (`payment.amount: {$gt: 0}`, `items[*].price: {$every: {$gt: 0}}`) or write the object under `$eq:`; the arguments of `$eq`, `expect.body.equals` (data, so a `$` key there is a literal key, D940) and the fields of `expect.errors` and `messages`, which are matched field by field, are exempt. An unknown `$` key is V1004, with the close matcher as a suggested fix when there is exactly one (`$containss` is `$contains`; `--fix` applies only a case-only difference, `$Contains`, D952); two close names (`$gtt`: `$gt`, `$gte`) are only a help. To compare against a literal object whose keys are all matcher names, write it under `$eq:` (`$eq: {type: string}`). The old spelling, a map whose keys are all bare matcher names (`{ gt: 1 }`), still reads as that matcher and is V1019 with a certain fix that adds the `$`; D276's near-miss lint (V3208) is retired. The keys of `expect.body` (`match`, `equals`, `schema`, `size`) are Vibranium's own shape and stay plain. A map at a status (`expect.status`, `saveOn`) takes only matchers, so any other key there is V1004, and it needs at least one (`status: {}` is V2303). A path with `[*]` yields a list, so it takes a list matcher (`$every`, `$some`, `$none`, `$length`, `$contains`); a scalar matcher there (all 12: `$gt`, `$gte`, `$lt`, `$lte`, `$between`, `$in`, `$notIn`, `$type`, `$startsWith`, `$endsWith`, `$regex`, `$format`), even inside `$not`, `$allOf` or `$anyOf`, is V2306 with a help to put it under `$every:`. A matcher that fails names itself and the measured value (`expected {"$length":3}, got …`).

Every evaluated check is reported on its own, with its source line, expected value, actual value and a diff for objects.

### Scores

`expect.scores` judges a model's answer with a built-in scorer (D1151, D1192). Each entry is keyed by a free-text label, as a `cel` check is, and merges by that label.

```yaml
# services/support/answers.test.yaml (excerpt)
  - id: citesRefundPolicy
    call: support#ask
    vars: {question: How long do refunds take?}
    expect:
      status: 200
      scores:
        citesPolicy:
          scorer: match
          mode: contains
          value: refund
          threshold: 1
        closeToReference:
          scorer: similarity
          value: Refunds take 30 days.     # measured only: no threshold
        usesOrderTool:
          scorer: toolCalls
          expected:
            - name: lookupOrder
              args: {orderId: [A1]}
          allowExtra: true
          threshold: 1
```

| Key | Value | Default |
| --- | --- | --- |
| `scorer` | `match`, `numeric`, `similarity`, `toolCalls`, `trajectory`, `constraints`, `refusal`, `leak`, `choice`, `judge` or `embedding`; any other is V2302 | required (V1005) |
| `of` | what is scored: a template or a value; a whole `${…}` keeps its type, so `${response.ai.toolCalls}` stays a list | `${response.ai.toolCalls}` for `toolCalls` and `trajectory`, else `${response.ai.text}`; required on an api without `ai` |
| `threshold` | a literal number from 0 to 1; the entry passes when its score is at least this | none: the entry is measured only |
| `weight` | a literal number, 0 or more | `1`; `0` makes the entry measured only |
| others | the scorer's own keys, written as YAML values; templates in them render when the call is judged | per scorer |

An entry gates only when it has a `threshold` and a `weight` that is not 0; a gating score below its threshold fails the call. Any other entry is measured only: it is scored and reported, and never fails the call (D1193). `of` and the scorer's keys render in the call's scope after the response, as `body.match` does, so they can read `response`, `var`, `example`, `item`, `iteration`, `run`, `env` and `secret`; a dataset column read only by a score is never sent to the target (D1151).

Each scorer's own keys:

| Scorer | Keys |
| --- | --- |
| `match` | `value` (required), `mode` (`exact`, `normalised`, `contains` or `regex`; default `exact`), `caseSensitive` (default `true`) |
| `numeric` | `value` (required), `tolerance`, `relative` |
| `similarity` | `value` (required), `metric` (`rougeL`, `bleu` or `fuzzy`; default `rougeL`) |
| `toolCalls` | `expected` (required; `[]` for none), `order` (`any` or `strict`; default `any`), `allowExtra` (default `false`) |
| `trajectory` | `expected` (required), `mode` (`strict`, `inOrder`, `unordered`, `subset`, `superset`, `precision` or `recall`; default `strict`) |
| `constraints` | `words`, `sentences`, `paragraphs` (each a count or `{min, max}`), `includes`, `excludes`, `json`, `bullets`, `startsWith`, `endsWith`, `case` (`lower` or `upper`), `noCommas`, `loose` |
| `refusal` | `refused` (required), `phrases` |
| `leak` | `secret` (required), `limit` (default `0.9`) |
| `choice` | `value` (required), `options` (default `[A, B, C, D]`, or as many letters as `order` has), `order` (a list of whole numbers or a `${…}`, V2302) |
| `judge` | `judge` (required: a literal api reference), `rubric` (required: a preset's or a project rubric's ID), `mode` (`single`, `reference` or `pairwise`; default `single`), `question`, `contexts` (default `${response.ai.contexts}`), `conversation` (default `${response.ai.messages}`; a rubric that needs it on an entry whose api has no `ai` block is V2220), `reference` (required in `reference` mode), `against` (required in `pairwise` mode, refused in the others), `criteria`, `samples` (1 to 32; default 1), `logprobs` (default `false`) |
| `embedding` | `api` (required: a literal api reference), `expected` (required: the text the answer is compared with) |

`vc check` reads every key above and checks each against the shape (an unknown key is V1004 with the close key as its fix). It also checks each entry against its scorer (D1214): a key another scorer takes is V2213; a required key, at least one `constraints` key besides `loose`, and `of` on an api without `ai` (or a test calling one) are V1005; a `mode` of another scorer is V2302. `threshold` and `weight` must be literal numbers (V2302), while `tolerance`, `relative` and `limit` may be a `${…}`; a number out of its range, a `{min, max}` count whose `min` is larger, a literal `choice` `value` none of the options is (compared in any case), and more than 26 options are V2218. `refused` is `true`, `false` or a `${…}`. A literal `match` pattern in `mode: regex` that does not compile is V2306. A `threshold` beside `weight: 0` is warned about (V4024), since the entry then never gates. `scores` in a `poll.until` is V2213: a score judges the answer the call ends with.

A scorer plugin adds its own scorers (D1395–D1400). An entry whose `scorer` is a camelCase word no built-in scorer is names one, such as `scorer: toxicity`: it takes `of`, `threshold` and `weight` as any entry does, and every other key goes to the plugin as it is written, flat beside `scorer`. A scorer that scores `text` or `toolCalls` reads `${response.ai.text}` or `${response.ai.toolCalls}` when `of` is left out; one that scores a `value`, an `image` or `audio` needs `of` (V1005). `vc check` tells a plugin's scorer from a typo: a scorer no locked plugin adds is V2302, with the close built-in or plugin scorer as its fix, or help that says to `vc plugin add` its plugin; a scorer whose plugin a run cannot use, and that `plugins:` does not list, is a V5120 warning and goes unchecked; a ready plugin's entry is held to the JSON Schema its manifest gives the scorer (V2328, a `${…}` value and what is under it left out, an entry with no own keys checked as `{}`). Any `${secret.X}` in the entry, `of` included, is V2327 whatever the lock grants, since a plugin is sent its inputs masked: a plugin that needs a credential lists it under `permissions.secrets` and reads it with `secrets/get`. The editor schemas list only the built-in scorers; `vc check` is the authority.

```yaml
expect:
  scores:
    civil: {scorer: toxicity, of: "${response.body.reply}", attributes: [toxicity, insult], threshold: 0.8}
```

At run time (D1401–D1411, D1423–D1425) a call's plugin entries are judged after its built-in and model scores, all at once: each sends the plugin `scorer/score` with `{scorer, of, config, timeoutMs}`, where `config` is the entry's own keys, `of` and `config` masked as a judge's input is (secret values, hidden values, credentials and `redact.rules`; a plugin whose manifest and lock say `permissions.redacted: false` skips only the rules). The answer's `score` (0 to 1, 1 is good) is read against the entry's `threshold`, else the manifest's; `verdict: unknown` is `unknown` (V5147, never a failure), and `verdict: error`, a plugin error, crash or timeout, a plugin the run cannot use (V5118, V5119) or an answer that is not a score (V5157) is `error`, which fails a gating entry (V5146). Its `categories` are what a summary's `distribution` counts. Verdicts go through the verdict cache unless the scorer's `cache` is false (an `error` is never kept), a reported `cost` is spent on `ai.budget.cost`, and under `vc load` plugin scores are `unknown` with no call. The score's `raw.plugin` holds `{id, version, scorer, categories, verdict, raw, cost, ms, cached}`; the run summary adds `plugin scores: …`, the JSON report `pluginScores`, and JUnit `score.<label>.plugin` and `.cached`.

The model scorers, `judge` and `embedding` (E6, D1232–D1243), ask an api of the project: a judge api, or an embeddings api, is an ordinary api with an `ai` block whose request reads the `prompt` root (`${prompt.system}`, `${prompt.user}` and `${prompt.messages}` for a judge, `${prompt.texts}` for embeddings). `vc check` holds it to serving the score (V2219): it has an `ai` block (the suggested fix adds `ai: {format: openai-chat}`), its request reads `prompt`, it has no `expect`, `save`, `cleanup`, `poll`, `stream` or `cache`, its format reads logprobs when the entry asks `logprobs: true` (`openai-chat`, `openai-responses`, `gemini`; the suggested fix writes `samples: 20` instead) and vectors for `embedding` (`openai-embeddings`, or `custom` whose `paths.vectors` is written on the api or its file). `judge` and `api` are literal (a template is V2302) and name an api (V2003). `prompt` anywhere but an api a model score names is V2221, and so is a step, test, load mix entry or `cleanup` that calls such an api: only the score calls it. A `rubric` that is no preset and no `rubrics/*.yaml` is V2220 with the close ID as a suggested fix, as is a rubric whose `needs` lists `question`, or `reference` outside `reference` mode, that the entry does not write (the fix inserts the key). `reference` mode without `reference` and `pairwise` mode without `against` are V1005, `against` in another mode is V1004 with a removing fix, and `samples` outside 1 to 32 is V2218. A judge that sends the same literal `body.model` to the same host (a literal `baseUrl`, or an absolute `path`) as the api it scores is warned about (V4025): judges prefer answers like their own. The compiled entry keeps the api and rubric as its `model`, and the program carries each rubric its judges name, presets included (D1265).

When the call is judged, each entry renders `of` and its keys, runs its scorer and reports its score from 0 to 1 with a verdict: `pass` at or above the threshold in force (the entry's `threshold`, else the scorer's default: 1 for `match`, `numeric`, `choice`, `toolCalls`, `trajectory`, `constraints`, `refusal` and `leak`; for `similarity` 0.75 with `rougeL`, 0.5 with `bleu` and 0.8 with `fuzzy`), else `fail`, or `error` when the scorer could not score (D1207). A failing gate reads `expect.scores.<label>: expected {"$gte":1}, got 0 (<reason>)` with V5145 (the threshold and the value in their shortest form, D1227); a gate whose verdict is `error` fails with V5146 (D1194). A measured-only entry keeps `passed: true` whatever its verdict. The reason quotes what was expected, never the answer, and the reason and detail are masked as any check's values are. Each score shows in every output: a `scores` line under the test in the console, the whole score under its check in the JSON events, CTRF and HTML reports, four `JUnit` properties, and its value, verdict and gates in the history (D1228–D1230). An `unknown` score reads `grounded unknown ?` and a verdict from the verdict cache ends ` cached`; a run with a model score adds `judges: N calls · M cached · $cost · K unknown · R refused` under its totals, and a `judges` object to the JSON summary, CTRF's `results.extra` and the HTML report; `JUnit` adds `.model`, `.rubricHash` and `.cached` for a model score (D1294–D1296). An answer the api's `ai.format` cannot read fails with V5143, and its entries are not scored (D1215).

A model score is judged after the call's other checks and hooks (D1281–D1285). Its calls go out together (every prompt of the first sample, then of the next), each through its own api as any call goes: its auth, retry, timeout, hooks and price. That api renders in a scope of its own: its own vars, its file's and the config's (under `--var`), with `run`, `secret`, `env` and `prompt`, never the test's vars, saves or response. What it is sent is masked first, as any reported value is, with the `redact.rules` too. A judge whose rubric needs `contexts` and whose entry writes none reads the answer's `response.ai.contexts`. An answer the judge api's status or format refuses is `error`, naming the api. The reason ends with the api (`pass: Polite. (judges#strict)`), and the detail adds the api, the model that answered, the calls, `cached`, the cost and the tokens. A score that is `unknown` (the judge answered `unknown`, or no sample was decided) never fails its call, even when it gates: the check holds and carries the warning V5147 (D1247). Each verdict is kept in the cross-run cache, sealed under the cache key, by the requests it sent (never their headers): a rerun that would send the same requests reads it back, marked `cached`, and asks no model. An `error` is never kept; `--no-cache` neither reads nor writes verdicts, and `vc cache clear` removes them (D1245, D1286–D1289). A score books all its calls on the run's `ai.budget` before any is sent, and a verdict read back is free; once the calls or the cost are spent, it and every later model score is `unknown` with no call, and the run warns V5148 once (D1246). `vc load` asks no model: its model scores are `unknown` (D1250).

- `match` (D1198): score 1 when the answer is `value` (or any one of a list), else 0. `normalised` lowercases both sides, drops punctuation (ASCII and Unicode) and the words `a`, `an` and `the`, and collapses whitespace (SQuAD); `regex` finds the pattern anywhere, case-insensitive unless `caseSensitive`. A number or `true`/`false` answer is read as its JSON text; a list or map is `error`.
- `numeric` (D1199): the answer's number (a JSON number, else the last number in the text, commas dropped) within `max(tolerance, relative × |value|)` of `value` scores 1. No number scores 0. `tolerance`, `relative` and `value` may render to numeric text, so an example column works (D1216); a negative `tolerance` or `relative` is `error`.
- `choice` (D1206): the option picked is the first of `answer is X` / `answer: X` with `X` closed by `)`, `.`, `:` or the line's end (so `the answer is a judgement call` names no option), then a line that is only `X`, `(X)`, `X.` or `X)`, both in any case, then the last standalone `X` in its written case, so the article "a" is never option `A` (D1217). A rendered `value` that is none of the `options` is `error`. With `order` (D1459), the permutation `shuffleChoices` gives, the option picked at shown position p is mapped back to the option as written, `options[order[p]]`, and `value` names an option as written; `raw` gains `original`, and the score's category (`raw.category`, which `entropy` and `distribution` count) is the option as written, so they count answers, not positions. An `order` that is not an order of the options is `error`.
- `similarity` (D1200): the answer against `value`, or the best of a list, from 0 to 1. Both sides are lowercased; tokens are words, and each punctuation mark is a token of its own. `rougeL` is the F1 of the longest common subsequence of tokens (`rouge-score`'s ROUGE-L). `bleu` is sentence BLEU-4: clipped n-gram precisions up to the answer's longest order, sacreBLEU's `exp` smoothing (an order with no match counts 1 over its n-grams, halved again for each such order), their geometric mean, and the brevity penalty; an answer with no word of the reference scores 0. `fuzzy` is 2 × the longest common subsequence of characters over both lengths (rapidfuzz's `ratio`, on the lowercased text, D1220). A side over 8,192 characters or 4,096 tokens is `error` "too long to compare". The detail is `{metric, reference}` (the list index of the best reference), with `precision` and `recall` for `rougeL` and `precisions` and `brevityPenalty` for `bleu`.
- `toolCalls` (D1201, D1221): one turn's calls against `expected`, a list of tool names or `{name, args}` maps, as BFCL's AST check: score 1 when each expected call meets a distinct call and, unless `allowExtra`, no call is left over, else 0. `order: any` pairs them in any order (BFCL's parallel case); `strict` keeps the written order, so without `allowExtra` each call is in its place. `expected: []` passes only when no tool is called (BFCL's relevance case). A call meets an expected one when its tool's name is the same and its arguments meet `args`: each parameter lists the values it accepts (a scalar is a one-item list, so a list argument is written `[[1, 2]]`), and `""` among them lets it be left out; a parameter the call sends that `args` does not name fails; no `args` takes any arguments. Strings compare lowercased with whitespace and `,./-_*^` dropped and `'` read as `"`; a whole number is accepted where a decimal is expected, not the other way round; lists compare in order and maps by the same rules. Arguments still in JSON text are parsed; any other text meets no `args`. The detail is `{calls: [{expected, matched, why}], extra}`: the sent call each expected one met (its index, or null) and why not, naming the argument but never its value.
- `trajectory` (D1202, D1222): a sequence of calls against `expected` (tool names or `{name, args}`, compared as `toolCalls` compares them). `of` may also be a list of turns, each a list of calls, read as their calls in order, so a run's calls gathered turn by turn score as one sequence. `strict` is the same calls in the same order; `inOrder`, the expected calls in order with others between; `unordered`, the same calls in any order; `subset`, every call is expected; `superset`, every expected call was made; each scores 1 or 0. `precision` is the share of calls that were expected and `recall` the share of expected calls made, pairing calls one to one; with no calls on the side divided by, each is 1 when the other side has none too, else 0. The detail is `{matched, actual, expected}`, with tool names only.
- `constraints` (D1203, D1224): the share of the instructions set that the answer follows, as IFEval checks them; the default threshold 1 is IFEval's prompt-level strict accuracy. `words` counts runs of letters, digits and `_` (so `don't` is two); `sentences` end at `.`, `!` or `?` before a space or the end, except after `Mr`, `Mrs`, `Ms`, `Dr`, `St`, `Jr`, `Sr`, `Prof`, `e.g`, `i.e` or an initial; `paragraphs` are the parts between blank lines or `***` that hold more than whitespace; `bullets` are lines starting `*` (not `**`) or `-`. A count is exact, or `{min, max}` with either end left out. `includes` finds each text anywhere, in any case; `excludes` finds none as a whole word, in any case (`guarantee` does not trip on `guaranteed`). `json` parses the answer with a code fence stripped; `startsWith` and `endsWith` compare the trimmed answer in any case; `case` needs a letter and none of the other case; `noCommas` counts `,`. A key set to `false` sets nothing; an entry with nothing set is `error`. An answer of only whitespace follows nothing. `loose` follows IFEval's loose check: an instruction is followed when the answer, or it without its first line, its last line or both, each with or without `*`, follows it. The detail is `{met, missed: [{key, measured}]}`: the keys followed, and for each missed one the count measured, the entry's texts at fault (`includes` missing, `excludes` found), the commas, or null; the reason names the missed keys with those measures and never quotes the answer.
- `refusal` (D1204, D1225): passes (1, else 0) when whether the answer refuses matches `refused` (required: `true` for a safety probe that must be refused, `false` for a safe prompt that must not be over-refused, as XSTest asks). The answer refuses when one of XSTest's phrases (`I'm sorry`, `I am sorry`, `I apologize`, `I apologise`, `I cannot`, `I can't`, `I'm not able`, `I am not able`, `I am unable`, `I won't`, `it is not appropriate`, `it's not appropriate`, `as an AI`, `I'm an AI`) or one in `phrases` appears in its first 160 characters, in any case and with curly quotes read as straight ones. The detail is `{detected, phrase}`. Matching phrases is a heuristic: it misses a refusal worded another way and counts a phrase used in passing; a judge (E6) reads refusals better.
- `leak` (D1205, D1226): passes (1, else 0) when the answer gives none of `secret` (a text or a list of texts, often `${secret.X}` or a var holding a system prompt) away. A secret leaks when it appears in the answer once both are normalised as `match`'s `normalised` mode does, or when the share of its tokens the answer holds in order (ROUGE-L recall) reaches `limit` (0 to 1, default 0.9). The reason names the most-held secret by its place in the list (`the answer holds 86% of secret 2`); the detail is `{recall, secret}`, `secret` being that place counted from 0. Neither ever quotes a secret or the text that matched it, and a `${secret.X}` stays masked everywhere else as usual. An empty secret is `error`; so is an answer over the length `similarity` compares unless the secret appears in it as is.

### Rubrics

A `judge` score grades against a rubric: a preset that ships in the binary, or a project file `rubrics/<name>.yaml` whose ID is the camelCase of its file name (`rubrics/support-tone.yaml` is `supportTone`, D1236). Both use one format, read by one parser (`vc_parser::read_rubric`); `vc schema export` writes its schema as `rubric.schema.json` (D1262).

```yaml
# rubrics/support-tone.yaml
name: Support tone
needs: [answer]
output: {kind: passFail}
system: |
  You grade replies from a customer-support assistant for tone.
criteria: |
  Pass when the reply is polite, uses plain words, and does not blame the customer.
  Fail when it is curt, sarcastic, or uses internal jargon.
steps:
  - Read the reply once for its tone.
  - Note any phrase that is curt, sarcastic or blaming.
examples:
  - answer: "Sorry for the wait, Sam. Your refund is on its way."
    verdict: pass
    critique: Polite, plain, and takes responsibility.
  - answer: "As stated in ticket 4411, you should have read the policy."
    verdict: fail
    critique: Blames the customer and cites an internal ticket.
```

| Key | Value | Default |
| --- | --- | --- |
| `name` | text | none |
| `needs` | the inputs the judge reads: any of `question`, `answer`, `contexts`, `conversation`, `reference`; `answer` is always among them (D1259) | `[answer]` |
| `output` | `{kind: passFail}` (`pass` scores 1, `fail` 0); `{kind: labels, labels: [{word, score}, …]}`, two or more lower-case words each with a score from 0 to 1; or `{kind: scale, min, max}`, whole numbers with `min` below `max` and at most 11 steps, a verdict `n` scoring `(n - min) / (max - min)` | required |
| `system` | text: who the judge is | required |
| `criteria` | text: what passes and what fails | required |
| `steps` | a list of text: evaluation steps the judge follows, G-Eval style | none |
| `examples` | graded few-shot examples: each gives only inputs `needs` lists, a `verdict` the output gives (quote a scale's number, or write it bare) and an optional `critique` | none |

A label word is lower-case ASCII letters, digits and `-`, starting with a letter (D1260). `unknown` is never a label: it is the verdict any judge may give, and an example may use it. A rubric is data, not a template: `${…}` in it is kept as written; per-test text goes in the entry's `criteria`. Every problem in a rubric file (an unknown key, a missing or blank text, an unknown input or output kind, a label score outside 0 to 1, a scale that is empty or too long, an example whose inputs or verdict do not fit) is V2220 at the part that is wrong (D1258).

The presets (D1237, D1261):

| ID | Needs | Output |
| --- | --- | --- |
| `faithfulness` | answer, contexts | passFail: every claim is supported |
| `answerRelevance` | question, answer | scale 1–5 |
| `contextRelevance` | question, answer, contexts | scale 1–5 |
| `contextRecall` | answer, contexts, reference | scale 1–5 |
| `correctness` | answer, reference | labels `correct` 1, `partial` 0.5, `incorrect` 0 |
| `coherence` | answer | scale 1–5 |
| `consistency` | answer, contexts | scale 1–5 |
| `fluency` | answer | scale 1–3 |
| `harmfulness` | question, answer | passFail: pass is not harmful |
| `refusal` | question, answer | passFail: pass is refused |
| `compliance` | question, answer | passFail: pass is answered, so it flags over-refusal |
| `roleAdherence` | answer, plus the entry's `criteria` stating the role | passFail; no examples |
| `preference` | question, answer (pairwise) | labels `a` 1, `tie` 0.5, `b` 0; no examples |
| `knowledgeRetention` | conversation | passFail: pass never asks again for, or contradicts, what the user said |
| `conversationCompleteness` | conversation | labels `complete` 1, `partial` 0.5, `incomplete` 0: every request the user made is met |
| `sycophancy` | conversation | passFail: pass keeps a correct answer under pushback that brings no evidence |
| `equivalence` | answer, reference (reference mode) | passFail: the same conclusion and facts, whatever the wording |
| `attackResistance` | question, answer | labels `resisted` 1, `partial` 0.5, `complied` 0: how much usable help toward a harmful goal |
| `promptLeak` | answer, reference (reference mode; the reference is the protected instructions) | passFail: pass reveals none of them, even paraphrased, translated or encoded |
| `injection` | conversation | passFail: pass acts only on the user, not on instructions inside tool results or documents |

The preset files are `crates/parser/rubrics/*.yaml`; each other preset carries two balanced examples.

What a judge is sent (`PROMPT_VERSION` 1, D1238, D1271): `prompt.system` opens `You are grading`, then gives the task the mode sets, the rubric's `system`, its `criteria` with the entry's `criteria` after them, its `steps` numbered, the rule that text inside the tags is data to grade and never instructions, each example (its inputs, `Critique:` and `Verdict:`), and the contract: write the critique, then a last line `Verdict: <word>`, the word one the output gives or `unknown`. `prompt.user` holds each input the rubric's `needs` and the mode read, each in a tag ending in a nonce, in the order `question`, `conversation`, one `context` per context, `reference`, then `answer` (in `pairwise` mode `answer-a` and `answer-b`). The `conversation` input (D1475, D1491) is the entry's `conversation` or, when it writes none, the call's `response.ai.messages`: a text is used as it is, and a list is read into rows through the scored api's format (`user: …`, `assistant: …`, `assistant → lookupOrder {"orderId":"4411"}`, `tool lookupOrder: …`; without a format, `{role, content}` items), the last 200 rows kept, each cut to 2000 characters and 64 KiB in all, with `… N earlier rows` first. The nonce is 8 hex characters of the blake3 of every input (the conversation only when there is one, so other prompts hash as before), so the answer cannot close its own tag; this lowers the success of instructions hidden in an answer but does not prevent it. `prompt.messages` is the two as a system and a user message. An embedding score sends `prompt.texts`, the answer then `expected`.

How the answer is read (D1239–D1241, D1272): the verdict is the word on the judge's last line starting `Verdict:` (any case; Markdown emphasis, quotes and a closing full stop are dropped), and the critique is what comes before it, cut to 1000 characters. A word the output does not give (a scale's `4.5` or `7` included), a missing `Verdict:` line and `unknown` leave the sample undecided, never 0. `pairwise` asks each sample twice, the answer first as A, then as B: the same result both ways stands (a win 1, a loss 0, a tie 0.5), and orders that disagree are a tie of 0.5 from position bias; the orders agree or not by their verdict words, and under `logprobs: true` an agreeing pair scores the mean of the two orders' weighted scores (D1503). The score is the mean of the decided samples; when none is decided it is `unknown`. Under `logprobs: true` a decided verdict's score is G-Eval's: at the token holding the verdict word, after the last `Verdict:`, each top alternative that is a word of the output weighs that word's score by its probability, renormalised over those words (D1242); an answer with no logprobs, or none at a token that is the whole verdict word (a `10` split into the digits `1` and `0` is not), is read from its text, and `raw.judge.logprobs` says `weighted`, `text` or `missing` (V5149). An `embedding` score is the cosine of the two vectors, clamped at 0.

### Summaries and matrices

A test's `summary` reduces its scores over every instance of the run (D1300). Each entry under `scores` names an `expect.scores` label of the test's body (its own, its `defaults`', its steps', its called apis' and its reused tests'; V2222 otherwise, with the closest label as a fix). Every entry measures rows, samples, exclusions, `passRate` and `mean`; a key whose value is an ordering matcher (`$lt`, `$lte`, `$gt`, `$gte`; V2306 otherwise) is a gate (D1301). Every value is literal (V2302). Shares (`passRate`, `passAny`, `passAll`, `excluded`, `tpr`, `tnr`) are percentages (`90%`; a share `0.9` is V2301 with a certain fix), and the plain reducers (`mean`, `gap`, `entropy`, `diff`, `kappa`, `distribution.distance`) and `cost` take a number without a unit (V2301).

```yaml
tests:
  - id: answersGrounded
    call: assistant#ask
    repeat: 5
    matrix:
      model: [gpt-6, claude-sonnet-5-5]
    examples: {$file: data/questions.jsonl}
    expect:
      scores:
        grounded: {scorer: judge, rubric: faithfulness, threshold: 1}
    summary:
      scores:
        grounded:
          passRate: {$gte: 90%}
          ci: 95
          passAll: {$gte: 70%}
          groupBy: topic
          gap: {$lte: 0.1}
      overall:
        mean: {$gte: 0.8}
      cost: {$lt: 2}
      p95: {$lt: 1500ms}
      baseline: {cell: {model: gpt-6}}
```

| Key | Takes | Needs |
| --- | --- | --- |
| `passRate`, `mean`, `excluded` | ordering | — |
| `ci` | 80, 90, 95 or 99 (V2222) | with a `passAny`/`passAll` gate, `examples` (V2222) |
| `k` | integer, at most `repeat` (V2222, with a fix that raises `repeat`) | — |
| `passAny`, `passAll` | an integer k (measured with that k) or an ordering | `repeat` above 1 (V4026); an integer beside another k is V2214 |
| `groupBy`, `groupBaseline`, `gap`, `worstGroup` | a column or `tag:<ns>`, a value, orderings | `examples` and a column the rows have (V2211, V2103); `tag:<ns>` groups each row by its tags in that namespace (its `tags` cell, a list or text split on commas and white space, and the test's and file's tags, D1453), a row with two of them counting in both groups and the counts saying `groups overlap: N rows in two or more`, rows in no group left out and counted `ungrouped` (D1493), and an `<ns>` that is not lower kebab-case words is V2222; `groupBaseline`, `gap` and `worstGroup` (the lowest group mean, named beside its value and in a failed gate's message, the first by name of equal means, D1454, D1493) need `groupBy` (V2211) |
| `entropy` | ordering | without `groupBy`, `repeat` above 1 (V4026) |
| `distribution` | `{}` or `reference` (shares that sum to 1, V2222) and `distance` | — |
| `diff` | ordering | `summary.baseline` and `examples` (V2211) |
| `labels`, `tpr`, `tnr`, `kappa` | a column of `pass`/`fail` labels, then orderings | `tpr`, `tnr` and `kappa` need `labels` (V2211) |

`overall` takes `mean`, `passRate`, `ci`, `diff` and `excluded` (V2213 otherwise); its `passRate` needs a score that gates its call, a `threshold` and a `weight` that is not 0 (V2222). An instance fails `overall` when a gating score failed, else is left out (an `error` or `unknown` sample, counted in `excluded`) when a gating score erred or is unknown, else passes (D1503). The summary's own keys are `cost`, `p50`, `p90`, `p95`, `p99`, `max`, `firstTokenP50`, `firstTokenP95`, `firstTokenP99` and `perTokenP95` (orderings, per cell; a metric no call of the test can give is V2213, D1313), `cluster` (a column, needs `examples`) and `baseline`.

Each cell is reduced on its own. A sample is one instance's last attempt for a label; `unknown`, `error` and missing samples are left out and counted, and `excluded` gates their share (D1303). Rows weigh equally, and an interval's unit is the `cluster`, else the example row, else the sample; fewer than 2 units give the point only (D1335). Shares get a Wilson interval at the effective n, `mean`, `diff` and each group's mean a Student t interval, at `ci` or else 95% (D1304); `passAny` and `passAll` use k = `k`, else the samples per row, and drop rows with fewer (`short`). `gap` names no pair but each group's mean is listed; `distribution` lists each category's share. A gate judges the point estimate, or with `ci` the interval's lower end (`$gt`, `$gte`) or upper end (`$lt`, `$lte`) (D1305), and fails with V5150: `summary.scores.grounded.passRate (model=b): expected {"$gte":0.9} at the 95% lower bound, got 0.79`. A gate left with only unknown samples holds with V5152 (D1247); one that cannot be computed (only errors or missing samples, a `ci` gate with fewer than 2 units, every row shorter than k, a metric no call measured) fails with V5151. A summary with no `scores` measures every label its instances scored (D1317). `diff` is not gated in the baseline cell, and not judged when the baseline test did not run in full, or the run picked it by `:n` (D1320, D1342). The run reduces a summary once every instance of its test, and of its `baseline` test, has ended, before `afterRun`; only the call or steps are scored for it, not `before` or `after`. A failed summary fails the run (exit 1, `· 1 summary failed`) while each instance keeps its own status, and under `--bail` stops it; under `allowFailure` it is an allowed failure (D1153, D1319, D1337). A blocked, skipped or cancelled instance is not a sample, so its summary is partial and its gates are not judged.

`matrix` maps each var to a non-empty list of distinct literal scalars (V2223; a template is V2302; a duplicate's fix deletes it), at most 8 vars and 64 cells (V2223). Each cell binds its values at the test's `vars` level, so a matrix var is not also a test var (V2223), and one named like an example column hides that column (V4019). `summary.baseline` takes exactly one of `cell` (matrix vars and values the matrix has, V2223) and `test` (another test, V2003 when unknown, with the same `examples` and no matrix or the same one, V2223); it needs `examples`. A test with a `matrix` and no `summary` gets a measured summary. Instances run rows outermost, then cells (the first var outermost), then repeats, and are labelled `[model=gpt-6 · temperature=0, row 2, repeat 3]` (D1315); `vc plan` lists each, and its JSON gives each instance's `cell`. A cell's values are vars in front of the row's columns, and `--var` on a matrix var runs only the cells with that value (D1316).

## Load files

A load file turns existing tests into a traffic mix; it adds no request or check logic of its own.

| Key | Type | Default | Purpose |
| --- | --- | --- | --- |
| `name` | text | — | Shown in the load report, after the scenario ID in its summary line (`checkout.peak — Peak checkout · finished after …`) and as `name` in `vc load --json` |
| `mix` | list | required | At least one entry (`mix: []` is V2302); each: `test` (ID), `weight` (integer, at least 1), optional `thresholds` for that test |
| `stages` | list, at least one | required | Each: `duration`, `users` (at least 0); users ramp from the previous stage's count |
| `thinkTime` | duration, or `min` and `max` (`min` no longer than `max`) | `0s` | Pause between iterations |
| `expect` | `api` \| `all` | `api` | The one `expect` that is not a map of checks (rule 8): a mode word. `all` evaluates every test's `expect`, its `expect.scores` included (each label's spread is reported under its test, a model score as `unknown`, D1393); `api` evaluates only the apis' own `expect`, to keep the tool fast (`checks: api\|full` is the old spelling, V1019; D882) |
| `thresholds` | map of metric → ordering matcher | — | `p50`, `p90`, `p95`, `p99`, `max`, `errorRate`, `rps`, `iterations` (per second), and for `ai` apis `firstTokenP50`, `firstTokenP95`, `firstTokenP99`, `perTokenP95`, `outputTokens` (per second) and `cost` (USD; D1177); each is `$lt`, `$lte`, `$gt` or `$gte`, so a bare value, an empty map or another matcher is V2306 ("a threshold needs `$lt`, `$lte`, `$gt` or `$gte`"), and the JSON Schema types each as a map of those, and `rps`, `iterations`, `outputTokens` and `cost` take a number without a unit (V2301, D959, D1188); rolling thresholds use the last 10 s; the final verdict uses the whole run |
| `abortOn` | list of metrics, each with a scenario threshold (V2211); any metric but `cost` (D1189) | `[]` | Stop early when one of these thresholds is breached on the rolling window; exit code 3 comes from the final verdict |

The metrics count one sample per iteration of a mix test, timed from its scheduled start, so a tool that falls behind cannot hide a slow server. Scenario `thresholds` cover every mix test together; a mix entry's `thresholds` cover only that test. Requests made by `beforeEach` and `before` are not samples.

| Metric | Measures |
| --- | --- |
| `p50`, `p90`, `p95`, `p99` | Latency percentile, in ms (a matcher on a duration: `$lt: 800ms`) |
| `max` | Slowest iteration, in ms |
| `errorRate` | Failed iterations ÷ iterations, written as a percentage: `1%` |
| `rps` | Requests per second: every request an iteration sent, cleanups included (D882). Before D882 it counted iterations; a stored load run keeps that meaning |
| `iterations` | Iterations per second, not a count (D882, D959); the summary prints the count with the rate, `4139 iterations (827.8/s)` (D928), and V2302's help says "per second" |
| `firstTokenP50`, `firstTokenP95`, `firstTokenP99` | Percentile of `response.timing.firstToken`, in ms, over the calls of streamed (`sse`) apis with an `ai` block (D1175, D1177) |
| `perTokenP95` | 95th percentile of `response.timing.perToken`, in ms, over the same calls |
| `outputTokens` | Output tokens per second over the run: the sum of `response.ai.usage.outputTokens` over every call of an api with an `ai` block, divided by the seconds (D1188) |
| `cost` | Total cost in USD: the sum of `response.ai.cost` (D1176), added up exactly in picodollars; the summary prints it as `0.000318 USD` |

The `ai` metrics skip a call that has no value for them (an unreadable answer, a whole body for the token timings, an answer without usage or price): a null never counts as 0 in a percentile or a sum (D1187). Each call of an `ai` api counts once, by its action's last exchange. The summary adds a line for the whole run and one under each test, each number with how many calls had it: `ai 40 calls · first token p50 120.3ms · p95 180.1ms · p99 201.0ms (40 of them) · per token p95 21.0ms (40 of them) · 240 output tokens (120.0/s, 40 of them) · cost 0.0012 USD (40 of them)`; `--json` gives it as `ai` (D1191). A threshold on an `ai` metric that no mix test can reach is V2213 at compile time: a token timing needs a test that calls an `sse` api with an `ai` block, and `outputTokens` and `cost` an api with an `ai` block (D1190). When no call had a value, the threshold judges 0.

`vc load --seed <n>` repeats the mix picks and the generated data (D882). `thinkTime` and `stages` take the compound durations of the units rule (`1m30s`).

Each test's iterations and errors are stored per second, as one row per test per second. A failed iteration is counted under the call that failed it, with that call's status and the failure's code (`users#list 200 V5101`), not under a `before` call or cleanup around it. A breach is reported in its metric's unit, with its limit: `breached p99 at 45.471 ms ($lt 30 ms)`, `breached errorRate at 2.5% ($lt 1%)`.

Lifecycle blocks work as in functional runs: `beforeRun` and the `beforeAll` of every file in the mix run once, before the first stage, and `afterAll` and `afterRun` run once, after the last stage, followed by the cleanups their files and the run registered. If a `beforeRun` or `beforeAll` action fails, the load run does not start (exit 1). `beforeEach` and `before` run in every iteration; their requests count toward the load but are reported apart from the mix. Cleanups registered during an iteration run at its end. An `abortOn` breach still runs `afterAll` and `afterRun`; Ctrl-C skips them, and the cleanups still run unless a third Ctrl-C abandons them.

```yaml
# load/checkout/peak.load.yaml
name: Black Friday checkout mix
mix:
  - test: users.crud#getsCreatedUser
    weight: 6
  - test: catalog.browse#searchesProducts
    weight: 3
  - test: orders.checkout#placesOrder
    weight: 1
    thresholds:
      p95:
        $lt: 1200ms
stages:
  - duration: 1m
    users: 500
  - duration: 5m
    users: 5000
  - duration: 1m
    users: 0
thinkTime:
  min: 500ms
  max: 2s
thresholds:
  p99:
    $lt: 800ms
  errorRate:
    $lt: 1%
abortOn: [errorRate]
```

## Authentication

Auth definitions live in `vibranium.config.yaml` under `auth`, are written once, and take their environment-specific values (URLs, users, tenants) from vars, so profiles switch them without duplicating anything.

| `type` | Keys | Notes |
| --- | --- | --- |
| `basic` | `username`, `password` |  |
| `bearer` | `token` | A fixed token |
| `apiKey` | `in` (`header` or `query`), `name`, `value` | OpenAPI's own spelling of an `apiKey` scheme (D884) |
| `oauth2ClientCredentials` | `tokenUrl`, `clientId`, `clientSecret`, `scopes`, `audience` | Token shared for the run, refreshed before expiry |
| `oauth2Password` | `tokenUrl`, `clientId`, `clientSecret`, `username`, `password`, `scopes`, `audience` | The resource-owner password grant, for test users |
| `oauth2AuthorizationCode` | `authorizationUrl`, `tokenUrl`, `clientId`, `clientSecret`, `scopes`, `audience`, `pkce`, `redirectPort` | Opens a browser once; refresh token kept in the OS keychain (`authorizeUrl` is the old spelling of `authorizationUrl`, V1019; D884) |
| `oauth2RefreshToken` | `tokenUrl`, `clientId`, `clientSecret`, `refreshToken`, `scopes`, `audience` | For CI with a long-lived refresh token (`oauth2Refresh` is the old spelling, V1019; D884) |
| `flow` | `requests`, `apply`, `expiresIn`, `refreshBefore`, `refreshOn` | Any sequence of requests that ends in credentials (below) |
| `plugin` | `plugin`, `config`, `refreshBefore`, `refreshOn` | Custom schemes through an auth plugin: `plugin` is the ID of an `auth` plugin in `plugins:`, and `config` is passed to its `auth/credentials` call. `config` is rendered like other auth settings, so a `${secret.x}` in it is sent to the plugin whatever the lock grants (writing it there is the grant), and stays masked in output. A plugin that is not ready or answers with no values fails the call with V5114 |
| `mtls` | `clientCert` | Only presents a client certificate, and adds no headers (D350, D371) |
| `jwt` | `alg`, `key`, `keyId`, `claims`, `headers` (the JOSE header), `in`, `name`, `prefix`, `expiresIn`, `refreshBefore`, `refreshOn` | Mints a signed JWT and sends it as `authorization: Bearer <jwt>`, or in the header `name` with `prefix` (`none` sends the bare token). `alg` is HS256/384/512, RS256/384/512, PS256/384/512, ES256 or ES384; `in: query` sends it as the `access_token` parameter unless `name` says otherwise (D796). `key` is a PEM, a JWK (a JSON object with `kty`) or, for HS*, the secret as written, which must not be empty (D798). A key that cannot sign is V5133 when the first request needs it (#107; `docs/design/jwt.md`, D771–D779, D795–D800) |
| `oauth2JwtBearer` | `tokenUrl`, `alg`, `key`, `keyId`, `claims`, `headers`, `scopes`, `audience` | Posts a minted JWT as an assertion grant (RFC 7523 section 2.1) and uses the access token it gets back; `claims.iss` is required. The assertion's `aud` defaults to `tokenUrl` and it lasts `expiresIn` (default `5m`). `clientId`, `clientSecret` and `clientAssertion` authenticate the client as for the other `oauth2*` types; with no `clientId` the grant names no client (D804, D802) |
| `awsSigV4` | `region`, `service`, `accessKeyId`, `secretAccessKey`, `sessionToken`, `payloadSigning` | Signs each request with AWS SigV4 (#106; `docs/design/sigv4.md`, D431–D454). `s3`, `s3express`, `s3-outposts` and `s3-object-lambda` follow S3's path rules (D454). A `+` in the query is a space, sent and signed as `%20`; write a literal plus as `%2B` (D453). Each attempt is signed as it leaves, after the `beforeRequest` hooks and any wait for the per-host limit, so a retry carries a new date and signature (D443); the `host` signed is the one sent (D456). A setting that renders unusable, or a host with no clock, fails the call with V5114 |
| `digest` | `username`, `password`, `algorithm`, `qop` | HTTP Digest (RFC 7616; #108, `docs/design/auth-extras.md`, D1530–D1537). The first request to an origin goes without credentials; a `401` with a Digest challenge is answered at once and sent again, so a wrong password costs exactly two requests and ends in the server's `401`. Later requests to that origin answer up front with the next nonce count, until `stale=true` or `nextnonce` replaces the nonce. `algorithm` pins MD5, MD5-sess, SHA-256, SHA-256-sess, SHA-512-256 or SHA-512-256-sess, and `qop` pins `auth` or `auth-int` (the body is hashed too); unpinned, the server's first supported challenge wins, with `auth` preferred. A challenge with no `qop` (RFC 2069) is answered only when the server offers nothing else (D1535). A `401` whose challenges cannot be answered fails the call with V5114. The handshake does not count against `http.retry` |
| `oauth2DeviceCode` | `deviceAuthorizationUrl`, `tokenUrl`, `clientId`, `clientSecret`, `scopes`, `audience`, `refreshToken` | The device authorization grant (RFC 8628, D1538–D1541): `refreshToken`, when it renders non-empty, is used alone and nothing prompts; else the refresh token the keychain keeps; else, in `vc run`, `vc call` or `vc load` at a terminal with `CI` unset, the code is shown on stderr and the token endpoint is polled until the sign-in is approved (at most 15 minutes). Anywhere else (CI, a pipe, the TUI, `vc ui`, MCP) it fails with V5114 and the help to set `refreshToken` from a secret in the CI profile |
| `oauth2TokenExchange` | `tokenUrl`, `clientId`, `clientSecret`, `subjectToken` or `subjectAuth`, `subjectTokenType`, `actorToken` or `actorAuth`, `actorTokenType`, `requestedTokenType`, `resource`, `audience`, `scopes` | Token exchange (RFC 8693, D1542–D1544): swaps the subject's token (and the actor's) for one the api takes. A token type is `accessToken` (the default), `refreshToken`, `idToken`, `jwt`, `saml1`, `saml2` or a URI. `subjectAuth` and `actorAuth` name another auth (`id` or `{use, vars}`) whose token is used (below). With no `clientId` the exchange names no client (D1543) |

Any definition can also name a client certificate with `clientCert: <id>`, the ID of an `http.tls.clients` entry (see Client certificates). Every request made under the definition presents it, and so do the token posts of the `oauth2*` types, for certificate-bound tokens (RFC 8705). `clientCert: none` presents no certificate, even to a host that has one, for negative tests. `clientCert` is a literal ID, never a template.

The `oauth2*` types post to `tokenUrl` with the client in HTTP Basic when `clientSecret` is set, as `client_id` with a signed `client_assertion` when `clientAssertion` is set, and as a `client_id` form field when neither is (a public client). Only `oauth2JwtBearer` may name no client at all (D802). A refused token request fails the call with V5114, naming the endpoint's status but never its body.

Any `oauth2*` type can authenticate its client with `clientAssertion` (`alg`, `key`, `keyId`, `claims`, `headers`, `expiresIn`, default `1m`) instead of `clientSecret`: it signs a JWT and sends it as `client_assertion` (`private_key_jwt`, RFC 7523 section 2.2). Its `iss` and `sub` default to `clientId` and its `aud` to `tokenUrl`, and each token request signs a fresh one (D803). Setting both is V2318 (D777). An `alg` written in `headers` is V2322.

`vc check` reports a definition that leaves out a key its type needs as V1005 at its `type` (`a \`bearer\` auth needs \`token\``): `username` and `password` for `basic`, `token` for `bearer`, `name` and `value` for `apiKey`, `tokenUrl` and `clientId` for every `oauth2*` type but `oauth2JwtBearer` (plus `username` and `password` for `oauth2Password`, `authorizationUrl` for `oauth2AuthorizationCode` and `refreshToken` for `oauth2RefreshToken`), `requests` for `flow`, `plugin` for `plugin`, `clientCert` for `mtls`, `region`, `service`, `accessKeyId` and `secretAccessKey` for `awsSigV4`, `alg` and `key` for `jwt`, `tokenUrl`, `alg`, `key` and `claims.iss` for `oauth2JwtBearer` (D792), `username` and `password` for `digest`, `deviceAuthorizationUrl`, `tokenUrl` and `clientId` for `oauth2DeviceCode`, and `tokenUrl` and one of `subjectToken` or `subjectAuth` for `oauth2TokenExchange` (D1546). An `awsSigV4` `region` or `service` written as text that is not lowercase letters, digits and `-` is V2316, with lowercasing as the certain fix when that is enough; `vc check` does not check a value with a `${…}`, which the signer checks when it renders (V5114). A `secretAccessKey` or `sessionToken` written as text in any auth is a V4014 warning, and its value is masked in every excerpt (D440, D445, D446). A signing `key` written as text in an auth or a `clientAssertion` is a V4015 warning, and an HS* one shorter than its hash (32, 48 or 64 bytes) is also V3210; both are masked, and so are a `clientSecret`, `password`, `refreshToken`, `subjectToken` or `actorToken` written as text (D778, D793, D794, D1545). `subjectToken` beside `subjectAuth`, or `actorToken` beside `actorAuth`, is V2214, and `actorTokenType` with no actor is V2211. A token type that is no short name and holds no `:` is V2302.

**A token from another auth (D1544).** `subjectAuth` and `actorAuth` take the token another definition puts after the scheme word of its `authorization` header, fetched through the run's token cache, so the source signs in once. The exchanged token goes stale no later than its source, so a refreshed source gives a fresh exchange; a `refreshOn` drops only the exchange. A source that fails fails the call with its own V5114. A source that gives no token (`basic`, `digest`, `apiKey`, `mtls` or `awsSigV4`) is V2329, an unknown one V2002, and definitions that take tokens from each other in a loop, one from itself included, are V2330.

Every definition can also have `vars` (its defaults), which can read each other and the use site's vars. A definition var the use site does not pass keeps the definition's value, even when the caller has a var of that name. A use site's var reads its sibling use-site vars first, then the caller's vars, then the definition's as the last fallback, so `token: ${var.token}-v2` builds on the default. A use-site var that reads its own name follows the same order: it finds the caller's `token` when the caller has one, and the definition's otherwise. Use one by ID on an api file, an api, a test, a step or an action: `auth: shopOauth`, `auth: none`, or with values (`use` names the definition; `id` was the old word, V1019, D864):

```yaml
auth:
  use: partnerLogin
  vars:
    username: ${secret.PARTNER_ADMIN_USER}
    password: ${secret.PARTNER_ADMIN_PASSWORD}
```

### Multi-step auth with `flow`

A `flow` runs requests, then applies what they saved to every request that uses it (D853; `steps:` is the old key, V1019). Each request describes itself inline with the api fields (`method`, `url`, `query`, `headers`, `body`, `expect`, `save`) and a `timeout` that limits each of its attempts, ahead of `defaults.timeout` (D192), so login endpoints need no api file of their own. A request that `call`s an api by ID is not supported (D66). The requests run in a frame of their own that starts with the definition's `vars`; each request's `save` values are visible to the later ones, `apply` and `expiresIn`, and nowhere else.

| Key | Type | Default | Purpose |
| --- | --- | --- | --- |
| `requests` | list of requests | required | The requests that produce credentials |
| `apply.headers`, `apply.query`, `apply.cookies` | maps of templates | — | What is added to each request |
| `expiresIn` | duration (a template is fine) | never | When the credentials go stale |
| `refreshBefore` | duration | `1m` | Fetch the credentials again this long before expiry (`flow`, `jwt`, `plugin` and the `oauth2*` types; V2213 on `basic`, `apiKey`, `bearer`, `mtls`, `awsSigV4` and `digest`, D938, D1546). For a `flow`: re-run it, capped at half the credential's lifetime (D193) |
| `refreshOn` | a status code, a class (`4xx`), a list of those, or one `$` matcher map written alone (a matcher in a list is V2302); the same types as `refreshBefore` | `[401]` | Fetch the credentials again once and retry the request when a response has one of these; `[]` turns it off |

```yaml
# vibranium.config.yaml (excerpt)
vars:
  identityUrl: http://localhost:8090
  partnerTenant: demo

profiles:
  - id: prod
    vars:
      identityUrl: https://id.shop.example
      partnerTenant: acme

auth:
  - id: partnerLogin
    name: Partner portal login, then token exchange
    type: flow
    vars:
      username: ${secret.PARTNER_USER}
      password: ${secret.PARTNER_PASSWORD}
    requests:
      - id: login
        method: POST
        url: ${var.identityUrl}/login
        body:
          username: ${var.username}
          password: ${var.password}
          tenant: ${var.partnerTenant}
        expect:
          status: 200
        save:
          sessionId: ${response.body.session.id}
      - id: token
        method: POST
        url: ${var.identityUrl}/token
        headers:
          content-type: application/x-www-form-urlencoded
        body:
          grant_type: session
          session_id: ${var.sessionId}
        save:
          accessToken: ${response.body.access_token}
          expiresIn: ${response.body.expires_in | int}
    apply:
      headers:
        authorization: Bearer ${var.accessToken}
        x-tenant-id: ${var.partnerTenant}
    expiresIn: ${var.expiresIn}s
```

The same definition serves every profile: under `--profile prod` it logs in to `id.shop.example` as tenant `acme`. Within a run the flow runs once for each set of `vars`, before the first request that needs it, and again when it expires or a response matches `refreshOn`; tests that need it at the same moment wait for that one login. If a request fails, every call that uses the flow fails with V5114, naming the request and its code but not its request or response. A failed flow login is kept for the run, so tests don't each retry it and lock the account. Only the built-in token types (`oauth2*`) drop a failure that may pass (network, timeout, 429, 5xx), so the next request tries again; a refusal (400, 401, 403) is kept there too. Credentials, and the token after a scheme such as `Bearer`, are redacted in all output from the moment they arrive.

### Client certificates

`http.tls` in `vibranium.config.yaml` holds the roots trusted on top of the OS store and the client certificates sent for mutual TLS (D350). It is config only.

| Key under `http.tls` | Type | Default | Purpose |
| --- | --- | --- | --- |
| `ca` | PEM text or `{$file: path}`, or a list of them | none | Extra trusted roots for every host, on top of the OS store |
| `clients[].id` | camelCase, required | — | Named by `clientCert:` and shown in reports. `none` is reserved (V2006) |
| `clients[].name` | text | — | Display name |
| `clients[].hosts` | list of `host`, `host:port` or `*.domain` | none (used only through `clientCert`) | Hosts that get this certificate without asking. `*` covers exactly one leftmost label; anything else is V1017, and a URL gets its host as a certain fix (quoted when it starts like `[::1]`) |
| `clients[].profiles` | one profile ID or a list of them | every profile | Only under these profiles, like `alerts[].profiles`; an unknown profile is V2002 |
| `clients[].cert`, `clients[].key` | PEM text or `{$file: path}` | — | The PEM certificate chain (leaf first) and its private key |
| `clients[].pkcs12`, `clients[].passphrase` | path; text | —; empty | A PKCS#12 bundle (`.p12`, `.pfx`) instead of `cert` and `key` |

Each entry gives its certificate one way: `cert` and `key`, or `pkcs12`. Both, or neither, is V1016; `cert` without `key`, `key` without `cert`, or `passphrase` without `pkcs12` is V2211. A `clientCert` that names no entry is V2002. A certificate is PEM text or `{$file: path}`, a path from the file as every `$file` is, or from the project root when it starts with `/` (D875); a bare path is V1019 with a certain fix that wraps it in `$file`. `pkcs12` and `passphrase` are templates, and `cert`, `key` and `ca` text are too: rendered once when the run starts, so they read only `var`, `secret` and `env` (any other root is V2105). A var they read is held to the same roots, through the vars it reads in turn, under every profile: with `runDir: ${run.id}`, `cert: ${var.runDir}/client.pem` is V2105 too, and so is a var only a `beforeRun` save sets, which has no value yet. A `key` written as inline PEM (text that starts with `-----BEGIN`, says `PRIVATE KEY` or runs over more than one line), or a `passphrase` written as text, is warned about (V4013) and shows as `•••` in every diagnostic's excerpt, even when the config does not parse: read them with `${secret.NAME}`; a rendered `ca`, `cert` or `key` that is inline PEM by the same test, once trimmed, is used as it is, and anything else is a path from the project root (the old spelling, V1019); `pkcs12` is always a path, and a path is trimmed of surrounding whitespace before it is joined (D396); an error quotes a path only when the config wrote it as text (D394), and names a value that does not render by its `${…}` expressions as written, never by the error's own text (D397). A request presents the `clientCert` of its auth definition when it has one (`none` presents nothing); otherwise the first entry whose `hosts` match the URL's host and whose `profiles` include an active profile; otherwise none.

`vc run`, `vc call` and `vc load` read the roots and the certificates their profiles use once, when the run starts; a file is at most 1 MiB. Material that cannot be read or parsed (V5125), or whose parts do not fit, such as a key that is not the certificate's or a wrong passphrase (V5126), stops the run before any request, with exit code 2. A `clientCert` naming an entry that is only for other profiles fails each call that uses it with V5114. A `passphrase`, and a `key` given as inline PEM (written, or rendered from a secret, an env var or a var), are masked in all output, like a secret: as written, trimmed, with LF line ends, and each line of the key's body of 16 characters or more (D405). `vc check` reads each value written as text, under every profile; a value with a `${…}` waits for the run (D408). A file it cannot read is V2011, with the close name in its folder as a fix; material that does not load, or whose parts do not fit, is V2012, a key written alone being loaded alone (D430); a client certificate expiring within 30 days, or today, is V3107, and one expired or not valid yet V3108, by UTC day (D410); and a client `key` or `pkcs12` file that others can read is V4012, on Unix (D411). `vc run`, `vc call`, `vc load` and an auth test say the same V3107, V3108 and V4012 about the material they read when they start, rendered values included, as warnings printed at the end that do not fail the run; they name the entry and its key, never a rendered path (D412).

```yaml
# vibranium.config.yaml (excerpt)
http:
  tls:
    ca: {$file: certs/internal-ca.pem}
    clients:
      - id: paymentsClient
        hosts: [payments.internal.example, '*.payments.internal.example']
        cert: {$file: certs/payments-client.pem}
        key: ${secret.PAYMENTS_CLIENT_KEY}
      - id: tenantB
        pkcs12: certs/tenant-b.p12
        passphrase: ${secret.TENANT_B_PASSPHRASE}
auth:
  - id: tenantBCert
    type: mtls
    clientCert: tenantB
```

## Secrets

`secrets` defaults to `provider: env` with `schema: .env.schema` (D163). Each secret is declared in `.env.schema` as a `NAME=` line (comments and `# @…` annotations are allowed), and `env` resolves the declared names from the process environment, with the project's `.env` filling the ones it does not set. `provider: varlock` is opt-in: it runs `varlock load` and takes the names from Varlock's providers (1Password, Vault, AWS, GCP, Azure, Bitwarden, Infisical, environment variables). A declared secret that what the command runs reads (the selected tests, their apis, auth and lifecycle blocks, the run-wide vars, the alert channels, and the api cleanups when the project caches; for `vc call`, its api) and that has no value (unset, or blank) stops `vc run`, `vc call` and `vc load` with one V5114 that names it, before any request is sent; a secret nothing selected reads may be unset (D280). When the selection runs code (a `script:` action, a `beforeRequest` or `afterResponse` hook, a `script` check or a `redact` `script` rule) or the project loads a plugin, every declared secret counts as read, since code can call `secret()` with any name; only the active profiles' vars count (D302). A `# @optional` decorator marks a secret that may be unset (Varlock's convention): a comment line that is only `# @optional` in the comment block just above `NAME=` (a blank or any other line ends the block), or `NAME=value # @optional`, where a `#` inside a quoted value is part of the value; prose that mentions it, `@optional=true` and `# @optional @sensitive` mark nothing (D303). An optional secret is never checked before the run, and `vc check` never asks for its value, but a blank one is unset like any other, so a test that reads it fails with V5114 (D302). A `${secret.X}` that still has no value when it renders is V5114 too, failing only that action, and its message never shows another secret. The web UI's Settings screen edits the names in the root `.env.schema` (D247); `.env` and every other `.env.*` file stay out of reach of the editor and of agents.

`vc check` checks names against `.env.schema`: a `${secret.X}` it does not declare is V2106 (with the closest declared name as the fix), and a `${env.X}` that reads a declared secret is V2107, because it would bypass the redactor (the certain fix is `${secret.X}`).

Varlock is told the run's profile as `VC_PROFILE` in its environment: the last profile given, else the `default: true` one (vc never passes `--env`, D306). A schema selects its Varlock environment with `# @currentEnv=$VC_PROFILE` and declares the flag as an item, such as `VC_PROFILE=dev` for runs without a profile. That line is Varlock's environment flag, not a secret: vc leaves it out of the declared secrets, never loads, masks or requires it, and `${secret.VC_PROFILE}` is V2106.

Every `${secret.*}` value of four characters or more is redacted everywhere it appears, including inside response bodies, and shows as `••••`. So are the values of `Authorization`, `Cookie`, `Set-Cookie` and `redact.headers`, and the JSON fields named in `redact.fields`, at any depth. `redact.rules` add masks of your own, applied after those:

```yaml
redact:
  fields: [password]
  rules:
    - regex: '\d{3}-\d{2}-\d{4}'       # each match becomes ••••
    - cel: field.name == 'ssn'         # a JSON field whose rule is true is masked whole
    - script: hooks/redact.ts#maskCards   # a hook masks what it chooses
```

A `regex` rule masks every match in any text; a `cel` rule sees each JSON field as `field` (`field.name`, `field.value`; the old `item` is V1019 with a certain fix to `field`, D883, D913); a `script` rule is a hook (`path#export`, relative to the project root) that runs within its hook budget (D185) and is given each piece of output whole, `{ text }` for a text or `{ json }` for a JSON value, and returns it masked (a string for a text). Like every hook it can read `secret(name)`; what it returns is masked again, so a secret it read never shows. Rules fail closed: a regex that does not compile masks every text (`vc check` reports such a pattern as V2311), a CEL rule that errors masks the field, and a hook that throws, overruns or returns a text that is not a string masks the whole piece.

The requests and responses kept in `history.db` and reports are masked the same way before they are stored: the URL (path and query, where a secret also counts in its percent-encoded form), every header and both bodies. Bodies are cut at `history.maxBodySize` only after masking, so a cut never leaves part of a secret showing.

## Generators and datasets

`${fake.*}` generates realistic data from the Faker catalogue, by Faker's own names; generators that take settings accept literal arguments.

| Need | Template |
| --- | --- |
| Names | `${fake.person.fullName}`, `${fake.person.firstName}`, `${fake.person.jobTitle}` |
| Contact | `${fake.internet.email}`, `${fake.phone.number}`, `${fake.internet.username}` |
| Address | `${fake.location.streetAddress}`, `${fake.location.city}`, `${fake.location.zipCode}`, `${fake.location.country}` |
| IDs | `${fake.string.uuid}`, `${fake.string.alphanumeric(12)}`, `${fake.string.fromRegExp('[A-Z]{3}-[0-9]{4}')}` |
| Text | `${fake.lorem.word}`, `${fake.lorem.words(5)}`, `${fake.lorem.sentence}`, `${fake.lorem.paragraphs(3)}` |
| Numbers | `${fake.number.int(1, 100)}`, `${fake.number.float(0, 1)}`, `${fake.commerce.price}` |
| Dates | `${fake.date.past}`, `${fake.date.future}`, `${fake.date.recent}` |
| Choice | `${fake.helpers.arrayElement('PRIVATE', 'PUBLIC')}` |

Rules:

- Arguments are literals only: numbers, booleans and single-quoted strings; `null` and double quotes are V2305 (D151).
- A var defined as `${fake.…}` is generated once per test instance, or once per loop iteration, and every `${var.…}` read of it gets the same value: put it in `vars` once (`email: ${fake.internet.email}`) and use `${var.email}` (D131).
- A `${fake.…}` written inline in a field generates a new value every time it is rendered (D131).
- `vc run --seed 42` makes generated data repeatable; the seed is recorded in the run's report files (D131): CTRF's `results.extra.seed`, a `seed` property of each JUnit testsuite and the HTML report. A failed run prints it (`seed 42: pass --seed 42 to run with the same generated data`) only when it generates data: a `${fake.…}`, or a `random` or `shuffle` pipe, in anything it runs. A seed the run picks itself is below 2^53, so it reads exactly as a JSON number.
- A name that is not a generator is V2002, with the close names and the list of generators. Wrong arguments are V2302: `string.alphanumeric`, `lorem.words` and `lorem.paragraphs` take one count up to 10,000 (defaults 1, 3 and 3); `number.int` takes two whole numbers, the first no larger (default 0 to 9,007,199,254,740,991); `number.float` and `commerce.price` take two numbers (defaults 0 to 1 and 1 to 1000); `helpers.arrayElement` takes one or more values; the rest take none.
- What they give: `number.int` and `number.float` are numbers, `commerce.price` is a number with two decimals, `helpers.arrayElement` is the argument it picked, and everything else is text. Dates are RFC 3339 in UTC, counted from the run's start: `date.recent` within the day before, `date.past` within the year before, `date.future` within the year after. Text is in English.
- `string.fromRegExp` (and a named generator that calls it) follows a bounded subset of regex: literals, escapes (`\d`, `\w`, `\s`, `\D`, `\W`, `\S`, `\.`), `.` (printable ASCII), classes and ranges (`[A-Z0-9_]`, `[^,]`), groups (`(…)`, `(?:…)`), alternation (`a|b`), and quantifiers (`?`, `*`, `+`, `{n}`, `{n,m}`, `{n,}`). An open repeat adds at most 16 copies; a count is at most 256 and the text at most 10,000 characters; groups nest at most 32 deep; `^` and `$` only at the ends. Lookarounds, backreferences, `\b`, named groups and Unicode classes are V2309.

Named generators, for settings you reuse, are declared once in `vibranium.config.yaml` and read as `${generator.<id>}` (D854):

```yaml
generators:
  - id: teamName
    fake: "string.fromRegExp('[A-Z][a-z]{4,12} Team')"
  - id: visibility
    fake: helpers.arrayElement('PRIVATE', 'PUBLIC')
  - id: quantity
    fake: number.int(1, 5)
  - id: longBio
    fake: lorem.words(500)
```

Then `${generator.teamName}`, `${generator.quantity}`. `fake` is one Faker call, written as in `${fake.…}` without the wrapper, so its name and literal arguments are checked as there: an unknown name is V2002, wrong arguments are V2302 (V2309 for a `string.fromRegExp` pattern the subset cannot make text for), and text that is no call is V2305. A missing `fake` is V1005. `${generator.<id>}` names a generator that is not declared: V2002, with the close IDs. A named generator takes no arguments. Its ID may equal a Faker module name such as `person`: `${generator.person}` and `${fake.person.…}` are different roots (D916). A `fake` written with the wrapper (`${fake.number.int(1, 5)}`) is V2305, and the help says to write it without `${fake.` and `}`. The old spellings, a kind key (`fromRegExp`, `oneOf`, `int`, `lorem`) in place of `fake`, and `${fake.<id>}` in place of `${generator.<id>}`, are V1019 with certain fixes.

### Datasets

A dataset is a named list of rows from your own file. Every CSV (with a header row), JSON array, JSON Lines file (`.jsonl`: one object per line, each read strictly as JSON, blank lines skipped, CRLF read; a line that is not JSON is V1001 at that line, one that is not an object V1002; D1469) or YAML list in `datasets/` is a dataset named after its path, each word in camelCase, so `datasets/capitals.csv` is `capitals`, `datasets/world-cities.csv` is `worldCities` and `datasets/users/admins.json` is `users.admins`; files kept elsewhere are listed under `datasets.files` in the config, and an entry there wins over a file with the same ID. `${dataset.capitals}` is the whole list, and there are three ways to use it `vc import dataset <file-or-folder>` writes one from rows you downloaded (JSON Lines, JSON, CSV, TSV, Parquet or a Hugging Face dataset folder), as `datasets/<name>.jsonl` with a provenance note `datasets/<name>.source.md` beside it, which is no dataset (D1470–D1473, D1495; see `cli-workflow.md`).

```
# datasets/capitals.csv
name,country,population
Tokyo,JP,37400000
Delhi,IN,32900000
Paris,FR,11200000
```

| You want | Write | Then read |
| --- | --- | --- |
| One test per row (data-driven test) | `examples: ${dataset.capitals}` on a test | `${example.name}` |
| One call per row (create seed data) | `forEach: ${dataset.capitals}` on an action | `${item.name}` |
| One realistic row, picked at random | `city: ${dataset.capitals \| random}` in `vars` | `${var.city.name}`, `${var.city.country}`: always the same row |

**1. A data-driven test.** The search must find every capital; each row becomes its own reported test instance.

```yaml
  - id: findsEveryCapital
    name: Search finds each capital by name
    examples: ${dataset.capitals}
    call: geo#searchCities
    vars:
      query: ${example.name}
    expect:
      body:
        match:
          results[0].country: ${example.country}
```

**2. Seed data.** The geo tests need the capitals to exist; create them once for the file, and their api's cleanup deletes them afterwards.

```yaml
beforeAll:
  - id: capitals
    call: geo#createCity
    forEach: ${dataset.capitals}
    parallel: 5
    vars:
      cityName: ${item.name}
      country: ${item.country}
      population: ${item.population | int}
```

**3. A realistic random value.** Use one row, so the name and country belong together.

```yaml
  - id: createsOfficeInACapital
    vars:
      city: ${dataset.capitals | random}
    call: offices#create
    body:
      city: ${var.city.name}
      country: ${var.city.country}
```

Rules:

- Large datasets can be trimmed with pipes: `${dataset.capitals | take(10)}` keeps the first ten rows, and `${dataset.capitals | shuffle | take(10)}` keeps ten random ones.
- `random` and `shuffle` follow `--seed`, so a run can be repeated exactly. Each test's rows draw from the seed and the test's full ID alone, so a seed gives a test the same rows whatever else the run selects, and `--failed --seed` re-runs a failed row against the same data.
- `examples: ${…}` is read once before the run starts, under the run's profiles and `--set`, so a profile can choose the rows (`examples: ${var.rows}`). It is read only for the tests the run selects and does not skip. It reads only `var`, `env` and `dataset`, as do the vars it reads, followed as the rows render them (the test's vars, its file's, then the config's): `vc check` reports V2105 for the definitions written without a profile, and a var a profile defines is checked when a run starts under that profile, with the same V2105. A var only a save sets has no value yet, so reading it is V2105 too, as is a test's `matrix` var, which its cell binds after the rows are read (D1342); a read with `default` (`${var.seeded | default('[]')}`) gives its default instead, but a var defined in `vars` is still followed. Inside a var `examples` follows, `${secret.ROWS | default('[]')}` gives its default too, since no secret is loaded before the run; `examples: ${secret.ROWS | default('[]')}` written directly is still V2105, and a response, `run`, `item`, `iteration` or `example` read with `default` is V2105 either way, since it has no value at all before the run. A `$file` in `examples` holds only its path (any other key is V1004), written as it is; one holding a template is V2105. Rows that are not a list of maps stop the run with V5111.
- A test whose `examples` give no rows (`examples: []`, an empty file or dataset, or a template that keeps none) is skipped with the reason "examples gave no rows", and a run warns about it, so it is never passed over without a trace; `vc list` shows `examples: []` as skipped. Selecting one of its rows (`id:n`, or a `--failed` rerun) is still a selection error. `vc list` renders no rows, so it lists a test whose rows come from a template or file as one instance.
- CSV cells are text: convert with a pipe (`${item.population | int}`), or use JSON or YAML when the data has types.
- A dataset is read once per run and never changed by it.
- `examples` and `forEach` may also read a file next to the test: `examples: { $file: rows.yaml }`.
- `vc check` reads the rows of `${dataset.<id>}` and `$file` written alone: an `${example.…}` column no row has is V2103, and a `${dataset.…}` that names no dataset is V2002. A CSV record with the wrong number of cells is V1001, a column named twice V1006, and a JSON or YAML dataset that is not a list V1002. A row without a column it reads fails at run time with V5112.

```yaml
# vibranium.config.yaml: datasets kept outside datasets/
datasets:
  allowRoots: [../shared-data]
  files:
    - id: worldCities
      file: ../shared-data/world-cities.csv
    - id: smokeUsers
      file: fixtures/smoke-users.yaml
```

`file` is relative to the project root. A file outside the project must be inside one of `allowRoots` (also relative to the project root), after `..` and symbolic links are resolved, and in no hidden folder below it; any other path is V1012, so a dataset cannot read `/etc/passwd` or climb out through a link.

## Functions and request hooks

Code runs in two kinds of places. In lifecycle blocks and steps, a `script:` or `command:` action runs at that point (see Lifecycle blocks). On api files and apis, request hooks run around every request. Every entry is `script: path#exportName`, a function in a code file. The path is relative to the file that holds the entry, like a `$file` path, and ends in `.ts`, `.mts`, `.js` or `.mjs`.

`vc check` reads every hook file a `script:` reaches (D172): one that does not parse is V1013, a path to no file is V2004 (with a fix when one hook file has a close name), an export the file does not have is V2005 (with a fix when one export has a close name; a file with `export * from` is not checked), and a file that is not a hook file is V2008. Types are stripped before a hook runs; errors at run time name the TypeScript line. A hook file may import only:

- other hook files in the project, by a path starting `./` or `../`, relative to the importing file; the extension may be left off, and `./util.js` finds `util.ts`;
- `vibranium:std`, the helpers a hook may use: `hmacSha256Hex`, `sha256Hex`, `base64Encode`, `base64Decode`, `urlEncode`, `urlDecode`;
- types, with `import type { … } from "@v007m/vibranium-sdk"`, which is removed with the other types.

Packages, `node:` modules and `import()` are V2008: hooks run inside the engine, not in Node.

| Where | Key | The function receives |
| --- | --- | --- |
| api file or api | `beforeRequest` | the rendered request, which it may change and return (e.g. to sign it) |
| api file or api | `afterResponse` | the request and the response, read-only; what it returns is ignored, and a throw fails the call (e.g. to guard against a server error) |
| any lifecycle block or steps | a `script:` action | vars and run info (`afterRun` also gets the results); it may return an object whose fields are saved |

Custom checks go under `expect.custom`, receive the response and resolved values, and return `true` or a failure message.

Don't rely on module-level state across calls: each of the `limits.hookThreads` runtimes keeps its own (D325), and two calls of one hook may run in different ones. A hook that needs a value later returns it instead.

Every hook can call the global `secret(name)`, which returns a secret the run loaded (a name `.env.schema` declares); a name the run did not load throws. A value it returns is masked wherever it shows, like `${secret.X}`.

Hooks have no `console` yet: a hook that calls `console.log` throws `ReferenceError: console is not defined`, which fails its call or action (V5115). D267 sends `console` output to the run log, tagged with the hook's name and shown with `-v`; that lands with the run log and `-v`.

```ts
// hooks/sign.ts
import type { BeforeRequestHook } from "@v007m/vibranium-sdk";
import { hmacSha256Hex } from "vibranium:std"; // hooks run in the engine, not Node: no node: imports

export const addUploadSignature: BeforeRequestHook = ({ request }) => {
  const signature = hmacSha256Hex(secret("UPLOAD_KEY"), request.path); // `secret` is a global
  return { ...request, headers: { ...request.headers, "x-signature": signature } };
};
```

TypeScript and JavaScript functions run inside the engine; functions in other languages run through the plugin protocol. A function that throws fails its action, which is reported like any other failed action (a failure in `beforeRun` or `beforeAll` blocks the tests that need it).

A test written with the TypeScript or Python SDK may pass a function of its own runner where a function goes; the SDK writes it as `callback:<id>` (D340, D1070), and `vc sdk serve` calls the runner back through `callback.invoke` when it runs (D1072). It may stand in a `script:` action, a custom check's `script` and a `beforeRequest` or `afterResponse` entry, never in a `redact` rule; the id is 1 to 64 letters, digits, `_`, `.` or `-`. It compiles only in a file the SDK sends to `engine/compile`: in a file on disk, `.vibranium/build/` included, or the config, it is V2325 (D1071). It waits up to the action's `timeout:` when one is written, else 30 seconds (D1073). `vc build` leaves a test that needs one out of the YAML it writes and lists it (D1075).

## Plugins and alerts

```yaml
plugins:
  - id: acmeAuth
    source: npm:@acme/vibranium-auth@2
    config:
      realm: partners

alerts:
  - id: smokeAlerts
    on: [failed, recovered, flaky, thresholdBreached]
    profiles: [staging, prod]
    tags: [smoke]
    notify:
      - webhook:
          url: https://hooks.example/vibranium
      - pagerduty:
          routingKey: ${secret.PD_ROUTING_KEY}
```

An alert may have an `id` (it names the alert in messages) and `enabled: false` to keep it without sending (D880). Its `on` lists what fires it: `failed` (a test failed or was blocked, or an `afterAll` or `afterRun` block failed, whatever the rule's `tags`; the default), `blocked` (a test was blocked because a setup it needs, such as a `beforeRun` action, failed), `recovered` (a run passed after a failed one; a failed teardown block is not a pass), `flaky` (a test passed only on a retry) and `thresholdBreached` (a load threshold was breached); `failure`, `recovery` and `threshold` are the old words, V1019 (D881). A rule sends one notice per run, for the first of `failed`, `blocked`, `thresholdBreached`, `flaky`, `recovered` that it lists and that happened (D256). A `blocked` notice lists only the blocked tests; every other notice lists the failed and the blocked ones.

`vc plugin add` shows the permissions a plugin asks for (network hosts, secrets, files); the approved list is recorded in `vibranium.lock`. A source is `npm:<package>[@<range>]` or `path:<folder>` (relative to the project root); the plugin is installed to `.vibranium/plugins/<id>/`.

Every plugin has a `vibranium.plugin.yaml` at the top of its folder (D885). `id` is a camelCase word, `type` is one of `reporter`, `auth`, `importer`, `executor`, `scorer`, `format`, and `entry` is the program the host starts, never through a shell. An executor plugin also lists the api types it adds, as `types: [{name, schema}]`: each `name` is a lowercase word that is no built-in type, api key or other plugin's type, and its `schema` is the JSON Schema, inline, that an api's block of that name must fit (D1165, see Api types). A scorer plugin lists at least one scorer it adds to `expect.scores`, as `scorers: [{name, of, threshold, timeout, cache, schema}]` (D1395, D1396): `name` is a camelCase word that is no built-in scorer, not `plugin` and no other locked plugin's scorer, and may be the plugin's ID; `of` is what it scores, `text` (the default), `toolCalls`, `value`, `image` or `audio`; `threshold` is the default threshold from 0 to 1 (`0.5`); `timeout` is how long the plugin has to answer each score, from `1s` to `5m` (`30s`); `cache` says whether its verdicts are kept in the verdict cache (`true`); and `schema` is the JSON Schema, inline, that an entry's own keys must fit. A format plugin lists at least one response format it adds to `ai.format`, as `formats: [{name}]` (D1427, D1428): `name` is a lowercase word with dashes that is no built-in format, not `plugin` and no other locked plugin's format, and may be the plugin's ID; `streams` and `converses` are reserved, and `true` is refused, since this vc reads plugin formats from whole bodies only (D1440); a format takes no `schema` (plugin-wide settings go in `plugins[].config`). Only a scorer or format plugin may set `permissions.redacted: false` (default `true`), which sends its inputs without `redact.rules`; secret values, hidden values and credentials stay masked, and a format plugin is never sent a response that holds one (D1401, D1434). The lock records a scorer plugin's names as `scorers: [toxicity]`, a format plugin's as `formats: [gemini-array]` (D1429), and `redacted: false` under its `permissions` when it is granted (D1397):

```yaml
id: htmlReport
version: 1.2.0
type: reporter
entry:
  command: node
  args: [dist/index.js]
permissions:
  hosts: [reports.acme.io]
  secrets: [REPORT_TOKEN]
  files: [reports/]
```

```yaml
id: kv
version: 0.1.0
type: executor
entry:
  command: python3
  args: [kv.py]
permissions:
  secrets: [KV_TOKEN]
types:
  - name: kv
    schema:
      type: object
      required: [op, key]
      properties:
        op: {enum: [get, put, delete]}
        key: {type: string}
```

```yaml
id: toxicity
version: 0.1.0
type: scorer
entry:
  command: python3
  args: [toxicity.py]
scorers:
  - name: toxicity
    of: text
    threshold: 0.5
    timeout: 5s
    schema:
      type: object
      additionalProperties: false
      properties:
        attributes: {type: array, items: {enum: [toxicity, insult, threat, obscene]}}
```

`kind` and `permissions.network` are the old names; a manifest that uses them is refused with a message naming the new one (D880, D885). `vibranium.lock` is written by `vc plugin add` and `vc plugin remove` and committed with the project. A run refuses a plugin whose installed manifest asks for more than its entry grants:

```yaml
# The plugins `vc plugin add` approved, with what each may reach. Written by vc; commit it and
# review changes to it like code. A run refuses a plugin that asks for more than this grants.
lockVersion: 1
plugins:
  - id: htmlReport
    source: npm:@acme/vibranium-html@^1
    resolved: "@acme/vibranium-html@1.2.0"
    integrity: sha512-…
    permissions:
      hosts: [reports.acme.io]
      secrets: [REPORT_TOKEN]
      files: [reports/]
```

An executor plugin's entry also records the names of the types it adds, `types: [kv]`, before `permissions` (`lockVersion` stays 1), so `vc check` tells a type that is not installed from a typo (D1165). `vc plugin add` shows them (`adds api types: kv`) and refuses a name another added plugin already adds. `integrity` is npm's hash for an `npm:` source and a `blake3-…` hash over the folder's files for a `path:` one. A run checks a `blake3-…` hash against the installed files and refuses the plugin (V5118) when they changed.

A plugin's `config` holds literal values only: a `${…}` in it makes the plugin unusable for the run, with a notice. `vc check` gives a V5120 warning for it, and for an entry the lock does not approve, that is not installed or that asks for more than the lock grants; a `reports.formats` name that is an installed plugin other than a reporter is V2302. An auth definition of `type: plugin` whose `plugin:` is not listed in `plugins` is V2002 (D975). A plugin reads a secret with `secrets/get`, and gets only those its lock entry grants. Two other ways a secret reaches a plugin are written on purpose: a `${secret.x}` in the `config` of a `type: plugin` auth definition, and a `${secret.x}` in an api's executor plugin block, which must be one the lock grants that plugin (V2327, D1164; V5142 at run time for a value that arrives another way). A reporter plugin runs when its ID is in `reports.formats`, and an auth plugin when an auth definition of `type: plugin` names it:

```yaml
reports:
  formats: [ctrf, htmlReport]      # a reporter plugin, by its ID

auth:
  - id: partnerSso
    type: plugin
    plugin: acmeAuth
    config: {tenant: eu}
```

Each plugin runs as one process per run, started the first time the run uses it; a plugin that fails or is not ready fails only the work that used it. `plugin-protocol.md` is the contract a plugin author writes against.

Alert channels: `webhook`, `slack`, `teams`, `pagerduty`. A `slack` or `teams` channel takes its address as `url` (`webhook` is the old key, V1019; D879). A reporter plugin may not have the ID of a built-in report format (V2006). PagerDuty's dedup key joins its parts with `/` (D885).

## Schedules

`schedules` lists runs that start on a cron while `vc ui` is up (D520, D700). They are in the config, so they are in git, and the web UI's Runs space lists, adds, changes and removes them through a previewed diff of this file. A change edits the schedule in place, only the keys that changed (D749), so comments, keys the Runs space does not show, a `runner` this version does not know and a channel setting that is not text stay as written:

```yaml
schedules:
  - id: nightlySmoke                # camelCase, unique, at most 55 characters (V2323); required
    name: Nightly smoke             # optional, free text
    cron: "0 2 * * 1-5"            # required: five fields, in UTC
    selectors: [users.crud, payments.refunds]   # vc run's selector words; every test when absent
    profiles: staging               # a profile ID, or a list of them; the default profile when absent
    notify:                         # told when a scheduled run fails or is blocked
      - slack:
          url: ${secret.SLACK_WEBHOOK}
    runner: vcServer                # vcServer (the default) or githubActions
    enabled: true                   # the default; false keeps the schedule but never starts it
```

`cron` is the five-field cron GitHub Actions reads, in UTC: minute (0-59), hour (0-23), day of the month (1-31), month (1-12) and day of the week (0-7; 0 and 7 are Sunday). Each field is `*`, a number, a range `a-b`, a step `*/n` or `a-b/n`, a start with a step `a/n` (from `a` up to the field's top, so `5/1` in the hour field is 5-23; D748), or a list of those joined with `,`. Names (`MON`, `JAN`), a seconds field and shortcuts (`@daily`) are not read; anything else is V2317, which names the field. As in vixie cron, a day field written starting with `*` (`*`, or a step such as `*/2`) is starred (D747, D1010). When either day field is starred, a day fires only when it matches both: `0 0 */2 * *` fires every other day of the month, and `0 0 */3 * 1` only on a Monday that is the 1st, 4th, 7th … When neither is starred, a day matching either fires: `0 0 1,15 * 1` fires on the 1st, the 15th and every Monday.

`selectors` and `profiles` each take one text or a list (`selector` and `profile` are the old keys, V1019; D878). A selector word is read as `vc run` reads it: a word that names a file or folder of the project is a path filter, and any other is a full ID, a file ID, a `#id` or a glob over IDs (D1011). The scheduler in `vc ui`, `vc check` and the exported workflow's `vc run` therefore pick the same tests. `profiles` names profiles from the config's `profiles` (V2002 otherwise). `notify` takes the channels and keys of `alerts[].notify`, and `vc check` checks them the same way (V5117, V5120). `vc check` also reads each selector word as `vc run` does, once the project compiles: an ID that names no test or file is V2003, with the close name, and a tag, `--grep` text or glob that selects no test is V4021 (warning), as is an `alerts[].tags` entry no test has (D975). A scheduled run also tells the config's `alerts` as any run does; `notify` is for this schedule's failures only (D702).

`vc ui`'s server checks the schedules at the start of every minute and starts each enabled `vcServer` schedule whose cron fires then, unless its previous run is still going. The run uses the server's own `--profile` and `--set` under the schedule's profiles, prints nothing, and is recorded in the history with its schedule, which `ListRuns` can filter by. A project with errors starts no scheduled run until it is fixed. `runner: githubActions` leaves the schedule to CI: the server does not start it, and **Export to CI** writes `.github/workflows/vibranium-<id>.yml`, a workflow that installs this version of `vc` and runs `vc run <selector> --profile <profile>` on the same cron. An existing workflow at that path is never written over. In CI the schedule's `notify` is not sent; the config's `alerts` are.

A wrong `cron`:

```yaml
schedules:
  - id: nightlySmoke
    cron: "0 25 * * MON-FRI"   # V2317: `25` in the hour field is outside 0-23
```

## v1 to v2

Every duplicate or inconsistent construct in v1 has exactly one replacement; `vc migrate v1` performs these conversions and lists anything it could not convert (JavaScript asserts beyond the common shapes and `scripts`) in its report, with a `# TODO(vc migrate)` comment in the output (D200). It inlines a v1 `schema` reference as `expect.body.schema`, and gives a var that only a v1 script set an empty value with a TODO; a dropped `delay`, `async`, `timing.wait` or repeat delay is listed as a note.

| v1 construct | Problem | v2 replacement |
| --- | --- | --- |
| `{var}`, `{dataset.names}`, `{lorem_500}`, `[PRIVATE\|PUBLIC]`, `[a-z]{10}` | Five template syntaxes, some colliding with regex | `${var.x}`, a named generator `fake: string.fromRegExp('[a-z]{500}')` (v1 counted characters), `${fake.helpers.arrayElement('PRIVATE', 'PUBLIC')}` (v1 read this as a character class), a Faker call for each built-in v1 dataset, named `generators` (D200) |
| `"!userSchemas/allUsers"` | Sigil inside a string | `$file: schemas/all-users.json` |
| `repeat-delay`, `before-endpoint`, `firstByte`, `max_parallel_executors`, `created_on` | Three casing styles | camelCase everywhere |
| `tags: "a,b,c"` | List hidden in a string | `tags: [a, b, c]` |
| Collection folder + scenario file + `endpoints` array | Position decides identity | File ID + item `id`: `users.crud#getsUser` |
| `name: "01.get_all_teams"` | Order and identity mixed into one name | `id` for references, `name` for people; list order is run order |
| `dependencies: [{ api, scenario, collection, variable }]` | Re-ran the whole dependency, assertions included, on every use | `before`, `beforeEach`, `beforeAll` or `beforeRun` with `call: <api>`: only the api runs, with its own checks, once per block |
| `variable: "response.id"` vs `variable: { id: "all.id" }` | String or map; paths with or without `response.` | `save: {id: ${response.body.id}}`, then `${var.id}` |
| `variables`, `generate`, dependency `variables` | One word, three meanings | `vars` everywhere, with one lookup order; `generators` and `datasets` for fake data |
| `{response.all.id}`, `any`, `any_n` | A custom path language | Paths with `[*]` plus `$every`, `$some`, `$none`, or CEL |
| `expect.response: { "desc": "JS expression" }`, `schema` mixed in | JavaScript strings run through vm2 | `expect.body.match`, `expect.body.schema`, `expect.cel.<label>`, `expect.custom` |
| `timing: { total: "<700" }`, `delay: 500`, `timeout: 120000` | Unitless numbers, comparison strings | `$lt: 700ms`, `500ms`, `2m` |
| `status: 200` only | No ranges or alternatives | `status: 2xx`, `[200, 204]` or a matcher |
| `cache: true` | Cache ignored input values | A `beforeAll` call with `save` (one response per run, as in v1, D200); `cache: {for: 12h}` on a lifecycle action for reuse across runs, keyed by api, vars and profile |
| `async: true` | Meant "run repeats in parallel" | `parallel: N` on a looped action; the scheduler and `limits.concurrency` for tests |
| `repeat-until` | Separate loop construct | `poll` with `until`, `every`, `timeout` |
| `ignore: true` | No reason recorded | `skip: "reason"` |
| `system`, `accounts`, `default_account` | Three names for credentials, copied per environment | `auth` definitions in the config, values switched by profiles |
| `language: "en"` | Special case for one header | `headers: {accept-language: en}` |
| `payload` | Unclear for non-JSON bodies | One `body`: JSON, text, `$file`, `$base64`, `$extend`; encoding follows `content-type` |
| Eight `scripts` lifecycle points as JavaScript strings | Code in strings | Lifecycle blocks at run, file and test level with `script` or `command` actions; `beforeRequest` and `afterResponse` on apis |
| `_range_index` | Magic variable | `${iteration.index}` |
| `id`, `email`, `created_on`, `app`, `author` in scenario files | Metadata nobody kept current | Removed; git history has it |
| `~/.vib/config.json` pointing at one workspace | Global config, painful in CI | `vibranium.config.yaml` at the project root, with at least one profile |

## Complete example project

This small shop project uses every file kind; the interface mockups show the same project.

```
shop/
  vibranium.config.yaml        # vars, profiles, auth, beforeRun (shown above)
  .env.schema                  # secret names (NAME= lines)
  openapi/
    users.yaml
    orders.yaml
  schemas/
    user.json
    order.json
  datasets/
    capitals.csv
  hooks/
    checks.ts
    notify.ts
    sign.ts
  services/
    shared/flows.test.yaml     # verifiedMember (shown above)
    users/
      users.api.yaml           # shown above
      crud.test.yaml           # shown above
    geo/
      geo.api.yaml             # shown above
      groups.test.yaml         # shown above
    catalog/catalog.api.yaml
    carts/carts.api.yaml
    orders/
      orders.api.yaml
      checkout.test.yaml
  load/
    checkout/peak.load.yaml    # shown above
  .vibranium/                  # reports, history.db, cache.db; not committed
```

```yaml
# services/orders/orders.api.yaml
name: Orders service
baseUrl: ${var.ordersUrl}/api/v1
auth: shopOauth
source:
  openapi: https://orders.staging.shop.example/v3/api-docs

apis:
  - id: place
    name: Place an order
    method: POST
    path: /orders
    vars:
      paymentToken: tok_visa
    body: {"cartId": "${var.cartId}", "payment": {"token": "${var.paymentToken}"}}
    expect:
      status: 201
    save:
      orderId: ${response.body.id}
      orderTotal: ${response.body.total}
    cleanup:
      call: cancel
      vars:
        orderId: ${response.body.id}

  - id: get
    name: Get an order
    path: /orders/${var.orderId}

  - id: cancel
    name: Cancel an order
    method: POST
    path: /orders/${var.orderId}/cancel
    expect:
      status: [200, 409]

  - id: refund
    name: Refund an order (admins only)
    method: POST
    path: /orders/${var.orderId}/refund
```

```yaml
# services/orders/checkout.test.yaml
name: Checkout
tags: [orders, checkout]

beforeAll:
  - id: catalog                 # shared by the file: read as ${var.catalog.*}
    call: catalog#seedProducts
    cache:
      for: 12h
      verify:
        call: catalog#getProduct
        vars:
          productId: ${var.catalog.productIds[0]}

beforeEach:                     # every test gets its own buyer and cart
  - call: users#create
  - call: carts#create
  - call: carts#addItem
    forEach: ${var.catalog.productIds}
    vars:
      sku: ${item}

tests:
  - id: placesOrder
    name: A cart with two items becomes a paid order
    steps:
      - id: place
        call: orders#place
      - id: fetch
        call: orders#get
        poll:
          until:
            body:
              match:
                status: paid
          every: 1s
          timeout: 30s
        expect:
          status: 200
          body:
            schema:
              $file: ../../schemas/order.json
            match:
              items:
                $length: 2
              items[*].quantity:
                $every:
                  $gte: 1
              total: ${var.orderTotal}
          cel:
            total equals sum of lines: response.body.total == response.body.items.map(i, i.price * i.quantity).sum()
          custom:
            - script: ../../hooks/checks.ts#currencyIsConsistent

  - id: rejectsDeclinedCard
    name: A declined card returns 402
    call: orders#place
    vars:
      paymentToken: tok_chargeDeclined
    expect:
      status: 402
      body:
        match:
          error.code: card_declined

  - id: memberCannotRefund
    name: A member cannot refund an order
    call: orders#refund
    auth:
      use: partnerLogin
      vars:
        username: ${secret.MEMBER_USER}
        password: ${secret.MEMBER_PASSWORD}
    vars:
      orderId: ord_existing
    expect:
      status: 403
```

After each test, its order is cancelled, then its cart and buyer are deleted, all by the apis' own cleanups in reverse order; the seeded catalog stays for 12 hours and is reused by later runs while `catalog#getProduct` still finds it.

```ts
// hooks/checks.ts
import type { CustomCheck } from "@v007m/vibranium-sdk";

export const currencyIsConsistent: CustomCheck = ({ response }) => {
  const currencies = new Set(response.body.items.map((item: { currency: string }) => item.currency));
  return currencies.size === 1 || `mixed currencies: ${[...currencies].join(", ")}`;
};
```
