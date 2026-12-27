# Plugin protocol

A Vibranium plugin is a separate program that the engine starts and talks to over its stdin and stdout. This page is the contract a plugin author writes against. The LLD's "Plugins" section describes how the host side is built; `syntax-reference.md` describes the `plugins:` config and `vibranium.lock`.

## Install and approval

`vc plugin add <source>` fetches a plugin, shows the permissions its manifest asks for, and installs it once they are approved.

- **Sources.** `npm:<package>[@<range>]` (packed with `npm pack`) or `path:<folder>` (a folder relative to the project root). No other scheme is accepted.
- **Where.** The plugin is installed to `.vibranium/plugins/<id>/`.
- **Lock.** `vibranium.lock` (YAML) records each approved plugin: its source, resolved version, integrity hash and the permissions granted. The host refuses to start a plugin whose manifest asks for more than the lock grants; run `vc plugin add` again to approve the new permissions. For a `path:` plugin the integrity is a `blake3-…` hash over the installed files (`.git`, `.vibranium` and `__pycache__` skipped), checked again on the plugin's first call in a run (off the async threads, and only for a plugin the run uses): files changed since the lock approved them fail its calls (V5118) until `vc plugin add` approves them again. A plugin must not write into its install folder; it keeps its own files in its data folder (below). An npm integrity is the tarball's and is checked when it is fetched. Installed files keep their permissions, so an executable entry stays executable.

## Manifest: `vibranium.plugin.yaml`

Every plugin has a manifest at the top of its folder.

```yaml
id: acmeReport           # camelCase; the name used in the config
version: 1.2.0
type: reporter           # reporter | auth | importer | executor | scorer | format
entry:
  command: python3       # a file in the plugin folder, or a program on PATH
  args: [report.py]
permissions:
  hosts: [api.acme.dev]     # hosts it may reach
  secrets: [REPORT_TOKEN]   # secrets it may ask for with secrets/get
  files: [reports/]         # project paths it may read or write
```

An executor plugin lists the api `types` it adds, a scorer plugin the `scorers` it adds (`name`, `of`, `threshold`, `timeout`, `cache`, `schema`) and a format plugin the response `formats` it adds (`name`; `streams` and `converses` are reserved and refused when `true`, and a format takes no `schema`); a scorer or format plugin may also set `permissions.redacted: false` (below). Any other key, such as the old `kind:` or `network:`, is refused when the plugin is added.

The OS holds the plugin's process to these permissions on Linux (Landlock) and macOS (Seatbelt); elsewhere they are declared and shown only (D254):

- **Files.** In the project, the plugin may read its install folder and read and write its data folder and the `files:` paths, which must be plain relative paths that stay inside the project (links resolved), or the plugin is not started. The rest of the project is closed to it. Outside the project it may read anything and write only the temporary folders (`vc`'s, and the absolute `TMPDIR`, `TEMP` and `TMP` the plugin is started with, which in the desktop app come from the login shell, D1837, each only when it is not a root, the home or a folder holding it, and is inside a system temporary folder or named `tmp`, `temp` or `.tmp`, D1841), `/dev/null` and `/dev/tty`. On Linux, Landlock grants only paths that exist, so a `files:` path not made yet is granted as make-and-write (not read or remove) beneath its nearest existing folder inside the project. The project root itself is never granted, so on Linux a file not made yet at the top of the project (`out.json`) stays closed until it exists. `vc` then prints one warning a run for each such file, `plugin `<id>` cannot make `<path>`, which it may write, until it exists: create the file first, or grant a path in a folder of the project`.
- **Network.** A plugin that names no `hosts:` host gets no network (on Linux, no TCP; Linux 6.7 or later). One that names any host may reach every host: neither OS filters by host name, so the list says what the plugin intends.
- On Linux `vc` starts the plugin through itself (`vc __vc-plugin-launcher …`), which confines itself and then becomes the plugin; Landlock is best effort, so a kernel without it runs the plugin unconfined. On macOS `vc` runs it under `sandbox-exec`; when that cannot start (for example when `vc` itself runs sandboxed), the plugin does not start, with V5119 saying why (D260).
- **Opting out.** To run plugins unconfined where they cannot be confined, set `plugins.allowUnconfined: true` in your user config (`~/.config/vibranium/config.yaml`) or `VC_PLUGINS_ALLOW_UNCONFINED=1` in the environment (the old `VIB_PLUGINS_ALLOW_UNCONFINED` is still read). It is never read from `vibranium.config.yaml`, a profile or `.env`, so a cloned project cannot switch confinement off. A plugin that runs unconfined (no Landlock, the opt-out, or an OS that cannot confine) prints one warning a run naming it, `plugin `<id>` runs unconfined: <why>`, and the run's report records it as a notice.

`importer` is accepted in the manifest, but no host methods exist for it yet.

## Transport

- JSON-RPC 2.0, one process per plugin per run, started on first use in the plugin's folder.
- Each message is framed as in LSP: a `Content-Length: <bytes>` header, a blank line (`\r\n\r\n`), then the UTF-8 JSON body. Other headers are ignored. A message is at most 16 MiB, and a header line, end of line included, at most 1 KiB of UTF-8; the stream may end only between messages, so an end inside the headers or the body breaks the session (D1047).
- stdout carries only protocol messages. stderr is passed through to the user's terminal.
- A message that is not a framed JSON-RPC object stops the plugin for the rest of the run: the calls in flight fail, and so does every later call.
- The plugin must read its stdin: a call it does not read within the call's deadline stops it the same way. The host holds at most 1023 of its messages unread; a plugin that writes more than that before the host reads them is stopped too. A stopped plugin's process is killed.
- The process gets only `PATH`, `HOME`, `USER`, `LANG`, `TMPDIR`, `TEMP`, `TMP`, `SYSTEMROOT` and `USERPROFILE` from the environment (in the desktop app, the login shell's, over the process's; a bare `entry.command` is found on that `PATH`, D1826), plus `VC_PLUGIN_DATA` (the old `VIB_PLUGIN_DATA` is set too): the absolute path of its data folder, `.vibranium/plugin-data/<id>/`, made before it starts; when a folder on the way to it is a link or not a folder, the plugin is not started. A plugin writes its state, caches and logs there, never into its install folder, which is checked against the lock. It never gets the run's secrets through the environment.

## Lifecycle

1. **`initialize`** (host → plugin, deadline 5 s), with params `{"protocolVersion": 1, "plugin": "<id>", "config": <plugins[].config or null>}`. Any result means the plugin is ready. An error or timeout fails every call to this plugin in the run. The host starts the process on the first call a run makes to it, so a plugin the run never uses never starts.

`plugins[].config` holds literal values only. A `${…}` in it makes the plugin unusable for the run, with a notice; a plugin reads a secret with `secrets/get`, so the lock decides which ones it gets.
2. Calls for the plugin's kind (below), each with a 30 s deadline.
3. **`shutdown`** (host → plugin, no params) when the run ends. After it, the host closes stdin. A plugin that has not exited within 1 s of each step is killed.

A plugin that crashes or exceeds a deadline fails only the work that used it: the reporter's output, or the requests using the auth. Later calls to a stopped plugin fail at once.

## Methods the host calls

| Kind | Method | Params | Result |
| --- | --- | --- | --- |
| reporter | `reporter/onEvent` | `{"event": <event>}`, in the form the `json` console format prints | ignored |
| reporter | `reporter/finish` | `{"summary": <run summary>}` | `{"files": [{"name": "report.html", "content": "<text>"}]}` |
| auth | `auth/credentials` | `{"auth": "<auth id>", "config": <the auth's config or null>}` | `{"headers": {…}, "query": {…}, "cookies": {…}, "expiresIn": <seconds>}` |
| executor | `executor/send` | `{"api": "<api full ID>", "type": "<type>", "request": <the api's rendered block>, "timeoutMs": <attempt timeout>}` | `{"status": <100–999, default 200>, "headers": {"<name>": "<text>"}, "body": <any JSON>}` |
| scorer | `scorer/score` | `{"scorer": "<name>", "of": <the value scored>, "config": <the entry's own keys>, "timeoutMs": <the scorer's timeout>}` | `{"score": <0–1, 1 is good>, "verdict": "pass"\|"fail"\|"unknown"\|"error", "reason": "<text>", "categories": ["<text>"], "raw": <any JSON>, "cost": <USD>}` |
| format | `format/read` | `{"format": "<name>", "response": {"status": <code>, "headers": {"<name>": "<text>"}, "body": <as `response.body` binds it>}, "timeoutMs": 30000}` | `{"text": "<text>", "toolCalls": [{"name", "id"?, "args"?}], "contexts": […], "finishReason": "<text>", "model": "<text>", "usage": {"inputTokens", "outputTokens", "cachedTokens", "cacheWriteTokens", "reasoningTokens"}, "logprobs"?: […], "vectors"?: [[…]]}`, or `{"mismatch": {"path", "expected", "message"?}}` |

- **Reporter events.** The host queues events (up to 1024) and sends them to `reporter/onEvent` one at a time, in order, without ever holding up the run: a plugin that falls a whole queue behind gets no more events, its report is not written, and the run names it once in a notice. `reporter/finish` is sent once every queued event has been answered.
- **Reporter files.** Each file is saved in the run's report folder. A `name` must be a relative path that stays inside that folder; any other name fails the reporter.
- **Auth config.** Unlike `plugins[].config`, an auth definition's `config` is rendered like any other auth setting, so it may hold `${secret.x}` or `${var.x}`. A secret written there is sent to the plugin whatever the lock grants: writing it into the auth definition is the grant. Every secret is in the redactor's set from the start of the run, so it never appears in events, logs or history.
- **Executor calls.** Each call to an api whose `type` the plugin adds sends `executor/send` once per attempt, through the run's pipeline, so retry, hooks, timing, the body size limit, the per-host limit and redaction apply as to an HTTP call (D1166). `request` is the api's block (its file's, with the api's own keys over it), rendered. The host waits `timeoutMs` plus 1 s; the call fails at its `timeout` with V5104, and an answer that comes later is dropped, leaving the plugin running for the next call. Calls work under `vc run`, `vc call` and `vc load`; `vc mock` does not serve plugin types.
- **Executor answers.** The answer is read as the response: `response.status`, `response.headers` and `response.body`, which a check or `save` reads as for HTTP. A `body` string is a text body, any other JSON a JSON body. An answer that is not an object, a `status` that is not a whole number from 100 to 999, or `headers` that is not an object of text fails the call with V5141. Events and reports name the call `<plugin>/<type>`.
- **Executor secrets.** Before sending, the host refuses a call whose rendered request holds the value of any run secret the lock does not grant the plugin, for example one reached through a var (`${var.token}` where `token` is `${secret.DB_PASSWORD}`), which `vc check`'s V2327 cannot see. The call fails with V5142, naming the secret and never its value, and nothing is sent. Values under four characters are not looked for.
- **Scorer calls.** Each `expect.scores` entry whose `scorer` a plugin adds sends one `scorer/score` per call, after the call's built-in and model scores; a call's plugin entries are sent at once, within the plugin's per-host limit (keyed `<id>:80`), so a plugin may answer out of order or micro-batch them (D1406). The params hold only the scorer, `of`, the entry's own keys (`config`, without `scorer`, `of`, `threshold` and `weight`) and `timeoutMs`: no headers, auth, vars or request. `of` defaults to the answer's text (`text`) or tool calls (`toolCalls`) on an `ai` api and is required otherwise; for `image` and `audio` it is sent as `{"kind", "mediaType", "data"}` (a data URL or bare base64, sniffed) or `{"kind", "url"}`, which the plugin fetches itself under its own `hosts` grant (vc never fetches for it). A params object over 16 MiB − 64 KiB is `error` and not sent. `of` and `config` pass the run's whole redactor (secret values, hidden values, credentials and `redact.rules`), base64 data excepted; with `permissions.redacted: false` (scorer plugins only, shown at add, recorded in the lock) they skip only `redact.rules` (D1401). The host waits the scorer's `timeout` (1s–5m, default 30s) and no longer; a late answer is dropped. Plugin scores are `unknown` under `vc load`, with no call. A verdict is kept in the verdict cache when the scorer's `cache` holds, keyed by the plugin, the lock's integrity, the scorer and the params, and an `error` is never kept.
- **Scorer answers.** `score` is a number from 0 to 1, where 1 is good, and is needed unless `verdict` is given; the entry's threshold, else the manifest's, decides pass or fail, and a `verdict` of `pass` or `fail` beside a score is kept as advice (`raw.plugin.verdict`). `verdict: unknown` is an `unknown` score, which never fails its call (V5147); `verdict: error` is an `error`. `reason` (cut to 1000 characters), `categories` (at most 64, each at most 64 characters; a summary's `distribution` counts them) and `raw` (at most 64 KiB, else `{"truncated": true, "bytes": n}`) are masked again before any report; `cost` is spent on `ai.budget.cost`. An answer that breaks a rule is `error` with V5157 in its reason. A JSON-RPC error, a crash, a timeout or a plugin the run cannot use is `error` with V5118 (V5119 when it cannot be confined), so a broken scorer never passes quietly.
- **Format reads.** A call to an api whose `ai.format` a format plugin adds sends `format/read` once per 2xx response, after the transport's last attempt and before the `afterResponse` hooks (a retried attempt is not read; each `poll` response is), within the plugin's per-host limit (keyed `<id>:80`), and waits 30 s (D1432, D1437). A non-2xx is not read: `response.ai` is null and the status check decides. The params hold only the format and the response's status, headers and body: no request, vars, auth or api. The headers a run hides (`Authorization`, `Cookie`, `Set-Cookie`, `x-api-key`, `x-goog-api-key`, `redact.headers`) read `••••`; the response then passes `redact.rules` unless the manifest and the lock both say `permissions.redacted: false` (D1434). A response holding any secret, credential or hidden value (four characters or more), granted or not, is never sent: the call fails with V5142. Params over 16 MiB − 64 KiB are not sent (V5143). Reads run under `vc load` too, so a slow plugin bounds the load rate; a plugin the run cannot use fails the call before it is sent (V5118).
- **Format answers.** The answer becomes `response.ai`, normalised as the built-in formats' (`finishReason` `STOP` reads `stop`, a tool call's `args` text is parsed as JSON, empty is `{}`; `logprobs` in the `openai-chat` shape; `vectors` a list of lists of numbers), with `cost` priced by `ai.price`, else the `model` it names (a `cost` it sends is ignored) and `messages` null. Every field may be left out. `{"mismatch": …}` fails the call with V5143 in the built-in wording (`` `<path>`: expected <expected>; the provider said: <message> ``); anything else that is not an answer fails it with V5158 naming the first wrong field. Every read failure (V5118, V5119, V5142, V5143, V5158) is judged as V5143 is: `response.ai` is null, no `expect.ai` check is judged, saves and cleanup are held back, and the `afterResponse` hooks still run, seeing `ai: null` (D1435, D1436).
- **Auth results.** At least one of `headers`, `query` or `cookies` must hold a value. Every value is treated as a secret and is redacted in output. Without `expiresIn`, the credentials are kept for the run.

## Methods the plugin calls

| Method | Params | Result |
| --- | --- | --- |
| `secrets/get` | `{"name": "<secret>"}` | `{"value": "<text>"}` |

The host answers `secrets/get` only for a secret that the manifest declares, the lock grants and the run has. Otherwise it returns error −32001.

## Errors

| Code | Meaning |
| --- | --- |
| −32001 | Permission denied: a secret, or a start-up, that the lock does not grant |
| −32002 | Deadline passed (set by the host when a call times out) |
| −32601 | Method not found |
| −32603 | Internal error (also used for an error object without a code) |

Every plugin failure is V5118 and names the plugin, the method and the JSON-RPC code, but for a plugin that cannot be confined on macOS, which is V5119 (above). A reporter plugin's failure becomes a run notice that starts with its code (the CLI prints it as `warning[V5118]: …`), and the plugin gets no more events; an auth plugin's failure fails the requests that use it, as V5114 like any other auth failure; an executor plugin's failure fails the call that used it (V5118, V5104 past its `timeout`, V5141 for an answer that is not a response, V5142 for a refused secret); a scorer plugin's failure makes its score `error` (V5146 when it gates), with V5118, V5119 or V5157 in the reason. A format plugin's failure fails the call that read with it, as an unreadable answer does (V5118, V5119, V5142, V5143 or V5158). A plugin the run cannot use (not installed, not approved, asking for more than the lock grants, or with a `${…}` in its `config`) is named in one run notice with the `vc plugin` command that fixes it (for a reporter in `reports.formats`, the notice ends `; its report is not written`), and an auth that names it fails with that reason. A plugin whose files changed since the lock approved them fails its first call with V5118 and the same fix.

## Using a plugin

```yaml
# vibranium.config.yaml
syntaxVersion: 2
profiles:
  - id: dev
    default: true
plugins:
  - id: acmeReport
    source: npm:@acme/vibranium-report@^1
    config: { theme: dark }
  - id: acmeSso
    source: npm:@acme/vibranium-sso@^2
reports:
  formats: [junit, acmeReport]     # a reporter plugin, by its ID

auth:
  - id: partnerSso
    type: plugin
    plugin: acmeSso                # an auth plugin, by its ID
    config: { tenant: eu }         # passed to `auth/credentials`
```
