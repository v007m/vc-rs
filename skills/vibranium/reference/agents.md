# Vibranium for agents: MCP, policy and machine output

The full pages are at https://v007m.github.io/vc-rs/agents/.

## Connecting the MCP server

`vc mcp` serves MCP over stdio from the project folder. `vc ui` serves the same tools over HTTP at `http://127.0.0.1:7420/mcp`, behind an agent token it prints at start (it changes on every start; keep it out of the repo).

| Client | Setup |
| --- | --- |
| Claude Code | `claude mcp add vibranium -- vc mcp` (`--scope project` writes `.mcp.json` for the team). Over HTTP: `claude mcp add --transport http vibranium http://127.0.0.1:7420/mcp --header "Authorization: Bearer <agent token>"` |
| Cursor | `.cursor/mcp.json`: `{"mcpServers": {"vibranium": {"command": "vc", "args": ["mcp"]}}}` |
| Codex | `~/.codex/config.toml`: `[mcp_servers.vibranium]`, `command = "vc"`, `args = ["mcp", "--project", "<dir>"]` |
| Others | A stdio server: command `vc`, arguments `mcp`, plus `--project <dir>` when the client starts elsewhere |

`vc mcp --profile staging` fixes the profile for the session; no tool can change it. `--set key=value` sets one config value.

## Tools

| Tool | Arguments | Returns |
| --- | --- | --- |
| `list_definitions` | `kind` (`tests`, `apis`, `files`; tests by default), `ids`, `tags` | IDs, names, tags, files |
| `search` | `query` (required) | Tests and apis whose ID or name contains the query (case ignored) |
| `get_definition` | `id` (required): `users.crud#getsUser` or `users#getUser` | The test or api resolved: request, vars, auth, checks and where each comes from (the `vc explain` text) |
| `check` | `paths` | Diagnostics, as `vc check --json` |
| `query_history` | `limit` (20), `run` (a number or `last`) | Runs, or one run with its tests |
| `explain_failure` | `test` (required), `run` | How the test ended in the run: status, failure message (with the diff) and what blocked it, beside its resolved definition |
| `run_tests` | `ids`, `tags`, `grep` | The run's result. With no selection it runs every test, so always pass one |
| `call_api` | `api` (required), `vars` (`{"userId": 7}`), `cleanup` | The response; its cleanup runs unless `cleanup: false` |
| `write_definition` | `path`, `text` (both required; the whole file) | Writes after compiling the project with the change |

- Input schemas are strict. A wrong or unknown argument comes back as an error of kind `arguments` that names the arguments the tool takes. Read the tool's schema and use those names.
- Errors are results with `isError: true` and `{kind, reason, help}`, where `kind` is `refused`, `arguments` or `error`. `help` says what to do next.
- Every call is logged with redacted arguments in the agent action log (`.vibranium/history.db`), with who approved it.
- MCP has no import, sync, load, rename or format tool. Use the shell for those, under the same guardrails.

## The policy: the `agents` block

Each profile may hold an `agents` block. The profile `vc mcp` or `vc ui` started with decides what an agent may do.

```yaml title="vibranium.config.yaml"
syntaxVersion: 2
project: shop
vars:
  usersUrl: http://localhost:7421
profiles:
  - id: dev
    default: true
    agents:
      run: allow                        # run_tests: allow, ask or deny
      call:                             # what a request does: read, change or delete
        read: allow                     # GET, HEAD, OPTIONS, a GraphQL query
        change: ask                     # POST, PUT, PATCH, a GraphQL mutation, a gRPC call
        delete: ask                     # DELETE; an api's `effect: read|change|delete` overrides
      write: ask                        # write_definition: allow, ask or deny
  - id: staging                         # no agents block: read only
    vars:
      usersUrl: https://users.staging.example
```

- **No block means read only**: list, search, get, check and history work; `run_tests`, `call_api` and `write_definition` are refused.
- **What a call needs**: `call_api` needs the effect of the api (read, change or delete; its `effect:` key wins) plus those of its cleanup chain (unless `cleanup: false`). `run_tests` needs `run` plus every effect the plan can send, lifecycle blocks and cleanups included. A run asks once for everything.
- **Code always asks**: a run or call that reaches a `command:` or `function:` action asks a person every time.
- **Writes are compiled first**: a `write_definition` that would add an error is refused before anyone is asked. `vibranium.config.yaml` is never writable by an agent.
- **Several profiles** (`--profile staging,eu`): each field is judged per profile and the strictest wins.

A refusal looks like this; it creates no approval request:

```json
{ "kind": "refused", "reason": "refused: staging: agents.run is deny", "help": "a person can widen the profile's `agents` block in vibranium.config.yaml, or approve the call with `vc approve <id>`" }
```

### Approvals

When a call needs a person, it waits in a queue for up to 10 minutes. Tell the user what you asked for and why, then:

- `vc approvals` lists the waiting requests (`--all` adds decided and expired ones);
- `vc approve <id>` lets one through; `--always` also saves a standing rule for the same profile, tool and effect (a `change` rule covers every change; it never turns a `run` or `write` that asks into an allow); `--deny` refuses it;
- the web UI's Agents page shows the same queue.

Never run `vc approve` yourself, edit the `agents` block, or switch to a wider profile to get past a refusal. Those are the user's decisions.

## Machine output

| Command | Prints |
| --- | --- |
| `vc check --json` | `{summary: {errors, warnings, infos}, diagnostics: [{code, severity, message, primary: {span: {path, line, column, endLine, endColumn}}, help, fixes: [{title, certain, edits: [{path, range: {start, end}, newText}]}]}]}`. Ranges are byte offsets, end exclusive |
| `vc plan --json` | Files, lifecycle actions and test instances, in order |
| `vc list tests\|apis\|files --json` | An array of definitions |
| `vc history --json` | Runs: `id`, `kind` (`run`, `load`, `adhoc`), `status`, `seed`, `startedMs`, `finishedMs` |
| `vc history show [run] --json` | `{run, tests: [{id, status, message, blockedBy, reason, attempts, durationMs}]}`. `message` holds the first failure with its diff |
| `vc load <id> --json` | The final load report |
| `vc run --json` (`--reporter json`) | One event per line (NDJSON) |

Run events, in order: `runStarted`, `fileStarted`, `actionStarted`, `exchanged` (method, url, status, ms), `checkEvaluated` (`check`: key, passed, expected, actual, diff, code, location), `warned`, `actionFinished`, `cleanupFinished`, `cleanupsAbandoned`, `testFinished`, `fileFinished`, `runFinished`, and last `summary` (status, totals, durationMs, profiles, artifacts). Events of one test share an `owner`; group by it, since tests run concurrently.

## Triage, step by step

1. `vc check --json`: fix every error first; a run never starts with one.
2. `vc run <selector> --json` or `run_tests`; note the run number and the `seed`.
3. For each failed test, `vc history show <run> --json` or `explain_failure`: read `message` and the failed `checkEvaluated` events.
4. Decide which side is wrong:
   - **The test**: a wrong expectation, a missing var or setup, data left by another test, a check too strict for a generated value. Fix the YAML, `vc check`, rerun just that test.
   - **The api**: a real regression. Report it with the request, the response and the failed check; do not change the test to pass.
   - **The environment**: connection, DNS and TLS errors (V5105), timeouts (V5104), 5xx from a dependency, missing secrets (V5114). Report them; do not add retries to hide them.
5. Blocked tests point at a failed `before*` action (`blockedBy`); fix that one first.
6. `vc run --failed` reruns what failed; `--seed <n>` replays the same generated data.
7. Flaky (passed on retry) tests are reported as such; investigate them instead of raising `retry.max`.
