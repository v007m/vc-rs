# The `vc` command line (for agents)

Every command takes `--project <dir>` (default: the nearest folder above with a `vibranium.config.yaml`) and `--help`. The full reference, one page per command, is at https://v007m.github.io/vc-rs/reference/cli/.

## Commands by job

| Job | Commands |
| --- | --- |
| Start | `vc init` (config and a sample that runs offline; `--no-sample`), `vc demo start --detach` / `stop` (the users service on :7421), `vc migrate v1` (from Vibranium 1), `vc schema export` (JSON Schema for editors), `vc completion <shell>`, `vc version` (build info; `--check` asks for a newer release) |
| Write | `vc new api\|test\|auth\|file`, `vc new suite safety --target <api>` (a starter safety suite for an LLM api), `vc call`, `vc import openapi\|graphql\|grpc\|har\|curl\|http\|postman\|bruno`, `vc import vibranium scratchpad:<collection>` (copies requests saved in the Scratch Pad into the project), `vc import dataset <file>` (rows for `examples:`), `vc sync`, `vc rename`, `vc fmt`, `vc skip` / `vc unskip` |
| Check | `vc check`, `vc plan`, `vc list`, `vc explain`, `vc config explain` |
| Run | `vc run` (`--by-tag <ns>` adds a rollup by tag namespace), `vc watch` (reruns on save), `vc load`, `vc mock` (serves the http apis on :7422 until Ctrl-C; point tests at it with `--set vars.<name>=<url>`) |
| Look back | `vc history`, `vc report`, `vc cache list\|clear` |
| Interfaces | `vc tui`, `vc ui` (web UI on port 7420, with MCP at `/mcp`; outside a project it opens the Client on the Scratch Pad, whose secrets `vc secrets … --scratchpad` manages), `vc mcp` (MCP over stdio), `vc sdk serve` (the SDKs' engine sidecar), `vc sdk generate` (typed code from the api files), `vc build` (writes the TS and Python SDK tests as YAML), `vc approvals` / `vc approve`, `vc plugin` |

## Exit codes

| Code | Means |
| --- | --- |
| 0 | Everything selected passed (flaky passes and allowed failures included) |
| 1 | A test failed or was blocked |
| 2 | Nothing ran: check errors, an empty selection (but `--changed` with no test touched exits 0), a bad flag, a missing secret |
| 3 | `vc load`: a threshold was breached |
| 4 | `vc sync --check`: the spec and the api files have drifted |
| 70 | Internal error. The message asks for a bug report |
| 130 | Cancelled (Ctrl-C). Cleanups still ran |

## Selectors

`vc run`, `vc plan`, `vc list tests` and `vc watch` take any mix of:

| Form | Picks |
| --- | --- |
| `users.crud#getsCreatedUser` | One test |
| `users.crud#rejectsBadEmail:2` | One example row or repeat |
| `users.crud` | A test file |
| `'users.*'`, `'*#rejects*'` | A glob on IDs, such as every file of a service (quote it for the shell) |
| `services/users/` | Files under a path |
| `-t smoke`, `-t 'users,!slow'` | A tag expression: `,` is or, `!` is not; repeat `-t` to require every one |
| `-g email` | Tests whose ID or name contains the text |
| `--changed [ref]` | Files changed since a git ref, or uncommitted changes. With no test touched it prints a note, writes no report and exits `0` (any other empty selection exits `2`) |
| `--changed-since 7d` | Files committed in the last hours, days or weeks |
| `--failed` | What failed or was blocked in the last run |
| `--include-skipped` | Also the tests marked `skip` |

A selection that matches nothing exits 2 (except `--changed` with no test touched: a note and 0) for `vc run` and `vc plan` (`vc list` prints a note and exits 0). `vc plan <selector>` shows what it picks without sending anything.

## `vc run`

| Flag | Does |
| --- | --- |
| `--profile dev,ci` | The active profiles, later ones win (default: the config's `default: true` one, `dev` after `vc init`) |
| `--set key=value` | One config setting over every other config layer (below) |
| `--var name=value` | One var, beating every other level (config, file, test, step, saved values); repeat for more. `vc load` takes it too |
| `--seed N` | Replays generated data; a failing run prints its seed |
| `--repeat N` | Runs every selected test N times |
| `--bail` | Stops at the first failure (cleanups still run) |
| `--strict` | Allowed failures fail the run |
| `--concurrency N` | Tests at once |
| `--reporter spec\|json`, `--json` | Console output; `--json` prints one JSON event per line |
| `--report ctrf,junit,html --out reports` | Report files; `--single-file` for one self-contained HTML |
| `--no-cache` | Ignore cached `beforeAll`/`beforeRun` results |

## Settings: layers, `--set` and `VC_*`

Lowest to highest: built-in defaults < user config (`~/.config/vibranium`) < `vibranium.config.yaml` < the active profiles, in order < `.env` < `VC_*` variables < `--set`. `vc config explain <key>` says which layer a value came from.

| `--set` key | Environment variable |
| --- | --- |
| `profiles` | `VC_PROFILES` |
| `limits.concurrency`, `limits.connectionsPerHost`, `defaults.timeout` | `VC_LIMITS_CONCURRENCY`, … |
| `defaults.retry.max`, `defaults.retry.delay` | `VC_DEFAULTS_RETRY_MAX`, … |
| `reports.dir`, `reports.formats`, `reports.html.layout` | `VC_REPORTS_DIR`, `VC_REPORTS_FORMATS` |
| `vars.<name>` | `VC_VAR_<name>` |

Also read: `VC_CACHE_KEY` (encrypts the run cache, for CI), `HTTPS_PROXY`/`HTTP_PROXY`/`NO_PROXY`, `NO_COLOR`.

## Writing and checking

| Command | Notes |
| --- | --- |
| `vc check [paths] [--json]` | Exit 0 clean, 2 errors. `--fix` shows the certain fixes (one possible meaning) and asks, and leaves suggested ones for you to apply; add `--yes` without a terminal |
| `vc explain V2003` / `vc explain <test-or-api-id>` | A code's page; or the request as it would be sent, with where each value came from |
| `vc plan [selector] [--json\|--dot]` | Order, lifecycle blocks, the instances, the profile |
| `vc list tests\|apis\|files [selector] [--json]` | IDs and names; `vc list tests --skipped` shows skips and the ones that have ended |
| `vc call <api> [--var k=v] [--no-cleanup]` | Sends one api and prints the response. Its cleanup runs unless `--no-cleanup`. `--save-as-test <fileId>#<id>` writes a test from it; `--expect-field body.id` adds checks |
| `vc new api <fileId>#<id> --path /x [--method POST]` | `--from-curl '<curl>'` reads a copied command (credentials are left out) |
| `vc new test <fileId>#<id> --from <api>` | `--negative` adds failing-input tests, `--auth` a no-auth test |
| `vc new auth <id> --type bearer` | Adds an auth definition; `--field key=value` sets a key (repeat it), a credential only as a template such as `${secret.PARTNER_TOKEN}` |
| `vc import openapi <spec-or-url> --id <service>` | `--tests`, `--negative`, `--auth`, `--include <tag-or-path>`, `--operation <operationId>` (repeat for more), `--header` (for a spec URL), `--dry-run`. Keeps a snapshot in `openapi/<service>.yaml` |
| `vc import graphql <schema> --id <fileId>` | SDL or introspection JSON, a URL or a path: one api per `Query` and `Mutation` root field with a var per required argument; the schema is copied beside the api file. No tests |
| `vc import grpc <file.proto \| grpc(s)://host:port> [--id <fileId>]` | Writes an api file per service: the `grpc` block (`service` and `proto` or `reflection: true`), one api per rpc with a zero-value `body`, an `exchange` stub for streaming rpcs. A `.proto` must sit under a `grpc.protoRoots` folder (default `proto/`); a server is asked by reflection. No tests are written; a `.proto` of several services needs `--id` |
| `vc import har\|curl\|http\|postman\|bruno <file>` | `--flow <fileId>#<testId>` also writes a test replaying the recording (har, postman, bruno); `--dry-run` |
| `vc sync [service] [--check]` | Merges spec changes into the api files and keeps your edits; `--check` exits 4 on drift |
| `vc rename <old> <new>` | Renames an ID and every reference |
| `vc fmt [paths]` | House style, comments kept |
| `vc skip <test> --reason "…" [--until date]` | `vc unskip` takes it back |

## Looking back

- `vc history [--limit N] [--json]` lists runs. `vc history show <run> --json` gives each test's status, message, diffs and timings. `vc history prune --keep N` drops older runs.
- `vc report [run] --format html,junit,ctrf --out reports` writes report files for a past run (the last one by default).
- `vc cache list` / `vc cache clear [id]` manage cached setup results.

## A CI recipe

```yaml skip
# .github/workflows/api-tests.yml
name: API tests
on: [push, pull_request]
jobs:
  api:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: curl --proto '=https' --tlsv1.2 -LsSf https://github.com/v007m/vc-rs/releases/latest/download/vc-cli-installer.sh | sh
      - uses: actions/cache@v4
        with:
          path: .vibranium
          key: vibranium-${{ github.ref_name }}-${{ github.run_id }}   # a new key each run, so the cache is saved again
          restore-keys: vibranium-${{ github.ref_name }}-
      - run: vc check
      - run: vc sync --check
      - run: vc run --profile ci --report junit,ctrf,html --out reports
        env:
          VC_CACHE_KEY: ${{ secrets.VC_CACHE_KEY }}
          USERS_TOKEN: ${{ secrets.USERS_TOKEN }}
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: api-reports
          path: reports
```

- Put CI-only values in a `ci` profile; secrets come from the CI's secret store as environment variables with the names in `.env.schema`.
- `vc check` and `vc sync --check` fail fast before any request. `vc run -t smoke` on every push and the full suite nightly keeps feedback quick.
- Schedules in the config (`schedules:` with `cron`, `selectors`, `profiles`) run under `vc ui` or export to GitHub Actions.
