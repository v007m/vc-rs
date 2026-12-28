# Project-free Client (the Scratch Pad) and Client v3 (#193)

Design note for #193. Sarath approved it on 24 December 2026; his answers are folded in below and the decisions are D1681–D1710 in Round 171 of the decision log. Where this note and a decision row disagree, the row wins. The mockup is `design/mockups/client-v3.html`.

Sarath asked for two things:

1. "I can't open the vibranium app without creating a project … project should be a prerequisite only for the tests part, not for the client."
2. "… can we have ui like normal rest clients, focussing on the api related elements more than test and other stuff?"

The findings in §1 were read from `master` at c02c24fa and `origin/s/desktop` at 3ec2aa4c.

## 0. Summary

- **Most of the project-free Client already exists for the web.** Round 107 (D760) made `/client` work in a folder with no `vibranium.config.yaml`. The engine sends an ad hoc request with no config (`crates/engine/src/adhoc_tests.rs:225`).
- **The desktop app is where it breaks.** The `s/desktop` skeleton demands a folder before it starts. Cancelling the picker quits the app with `no project folder was chosen` (`crates/apps/desktop/src/main.rs:36,53-55` on `origin/s/desktop`).
- **Even in the web, "project-free" means "in whatever folder `vc ui` started".** History lands in `<cwd>/.vibranium/history.db`. There are no environments, no auth and no saved requests without a project.
- **Design 1 adds the Scratch Pad.** It is a folder that vc manages in the user data directory and lays out like a project. Its config holds environments (profiles), vars and auth, and its api files are the saved requests. The engine treats it as an ordinary root, so compile, templates, auth, secrets and history all work unchanged. The desktop app and `vc ui` open it whenever no project is open. Test spaces show "Open or create a project". **Save to project** copies requests into `services/<service>/<service>.api.yaml` through a new `vibranium` importer, using the existing review, secret-lifting and digest-guarded write.
- **Design 2 rebuilds the Client** in the layout that Postman, Insomnia, Bruno, Hoppscotch, HTTPie and Thunder Client share:
  - a sidebar with Collections and History;
  - request tabs;
  - a request bar: method, URL, Send and Save;
  - request sub-tabs: Params, Headers, Body, Auth, Vars, and an optional Checks tab;
  - a response pane: status, time and size, then Body, Headers, Cookies, Timeline and Checks;
  - a real environment picker and a code export panel.

  Flows move to the Tests space, and Options and Output fold into menus.
- **Engine changes are small.** There is no new trait. There are three new adapter entries, all in existing registries or adapters: a user-data path, a `keychain` secrets provider and a `vibranium` importer. `EngineBuilder` gains one constructor, and the proto gains a few additive fields plus one narrow shell-request RPC for the desktop.

---

## 1. Findings (from the code)

### 1.1 What happens today with no `vibranium.config.yaml`

| Launcher | Behaviour | Where |
| --- | --- | --- |
| `vc ui` | `locate_or_start` catches `EngineError::NoProject` and builds `EngineBuilder::new(<cwd or --project>)`, so the engine is rooted at a folder with no config (D716) | `crates/apps/cli/src/ui.rs:40-52`, `crates/apps/cli/src/project.rs:71-86` |
| Web UI | `GetProject.configured` is false. The root layout shows `Onboarding` (Get started) only on views where `needsProject(path)` holds. `/client`, `/settings/user`, `/settings/appearance` and `/settings/help` are project-free (D760) | `web/src/routes/+layout.svelte:58-62`, `web/src/lib/shell/project.svelte.ts:100-110`, `crates/engine/src/project_info.rs:36` |
| Desktop (`s/desktop`) | `run()` calls `folder()`, which takes the first folder argument or else `rfd::FileDialog::pick_folder()`. Cancelling gives `DesktopError::NoFolder` and the app exits. A folder with no config is then served like `vc ui`'s (D716, D1594) | `origin/s/desktop:crates/apps/desktop/src/main.rs:35-56`, `serve.rs:44-50`, `error.rs:9-10` |
| Server | No RPC is refused for lack of a config. `GetProject` reports `configured`, and with no config the profiles and auth lists are empty | `proto/vibranium/engine/v1/engine.proto:198-210` |

**What the earlier change built.** The question "running just the rest client ui needs a config setup?" was answered by Round 107: **D760** (decision log line 1284), commit 66995871 (#147). It covers:

- `needsProject`;
- `adhoc_tests.rs:225` `an_ad_hoc_call_needs_no_project_config`;
- **Save as api…** in the Send menu. With no config it opens the setup prefilled from the request, then the HAR import (`web/src/lib/client/ClientScreen.svelte:80-97`).

D716, D731, D743, D759 and D760 together are the "project-free mode" that exists. There is no scratch store: **D539 says Client tabs live for the page and are not saved** (line 1019).

### 1.2 What an ad hoc request needs, and what needs a project

`Engine::call` (`crates/engine/src/call.rs:43-70`) runs these steps:

1. `adhoc::resolved` writes the call as the in-memory file `services/vc-adhoc/vc-adhoc.api.yaml` (`adhoc.rs:14-18,47-55,69-98`).
2. `ready` compiles the project with that file overlaid.
3. The agent gate runs (people are not gated).
4. `secrets_from` and `secure` resolve secrets.
5. `call_recording` begins the history run (`call.rs:119-131`).
6. The request is sent, masked and recorded.

| Concern | Needs a config? | Root-relative I/O today | Source |
| --- | --- | --- | --- |
| Compile and plan of the ad hoc file | No. An empty source set compiles, and no `auth` means `auth: none` | sources via `FsSources(root)` | `adhoc.rs:87`, `builder.rs:356-369` |
| Profiles and vars | Optional. With no config there are no profiles; the user config's `vars` still layer in | `DotEnv::read(root)`, user config `~/.config/vibranium/config.yaml` | `ports.rs:81-104,118-127`, `crates/adapters/system/src/user_config.rs:39-46` |
| Secrets | Only if the request uses `${secret.*}`: env, `.env` under root, or Varlock | `.env` under root | `ports.rs:86`, D163 |
| Auth by name | Needs a config `auth:` entry. `AdhocCall.auth` is "an auth ID from the project's config, or `none`" | — | `engine.proto:822-823`, D541 |
| History | No config needed, but it is **always** `<root>/.vibranium/history.db` | yes | `crates/engine/src/history.rs:23,155-170` |
| Compile cache, plugins, git, watcher | Not needed for a call, but each is rooted at `root` | `FsCompileCache`, `FsPluginStore`, `GitVcs`, `NotifyWatcher` (root) | `builder.rs:315-324` |
| Cookies | No jar exists. The response's Cookies tab only parses `Set-Cookie` | — | `web/src/lib/client/wire.ts`, `ResponsePanel.svelte:30` |
| Writes (Save as api, Init, Import) | Write under root through `SourceWriter`. Init writes the project skeleton there (D716) | yes | `builder.rs:356-369` |
| Tests, runs, load, schedules, agents and coverage | Need a compiled project with tests | — | — |

**Conclusion.** A single request needs nothing from a project. It does need a writable root for history. Environments, auth and saved requests need a config to live in.

### 1.3 Gaps behind Sarath's complaint

1. **The desktop blocks on a folder picker** (above).
2. **Project-free state is litter in a random folder.** `vc ui` started in `~` writes `~/.vibranium/history.db` on the first send. The desktop's would go into whatever folder was picked.
3. **No environments, auth or saved requests without a project.** The env pill is a link to `/settings` (`web/src/lib/shell/TopBar.svelte:72`), which is a project view, so it shows Get started.
4. **A scratch tab only has Params, Headers and Body** (`ScratchPanel.svelte:14-18`). It has no Auth tab and no body modes, and Copy as cURL is disabled for it (`RequestBar.svelte:36-37`).
5. **History re-opens only the method and URL** (`seams.ts`, `HistoryList.svelte` `onreopen`).
6. **The Client is test-heavy.** The sidebar has a Flows section (`ClientSidebar.svelte:88`). The screen has a whole flow mode (`ClientScreen.svelte:138,166`). An api tab's sub-tabs include Expect and Options (`RequestPanel.svelte:22-28`). The response tabs include Saved and Output (`ResponsePanel.svelte:35-41`).
7. **⌘T and ⌘W are not bound anywhere** (`web/src/lib/shell/keys.ts`). In a browser tab Chrome reserves them along with ⌘N and ⌃Tab, so `vc ui` cannot take them. WKWebView in the desktop can.

---

## 2. Design 1: the project-free Client (the Scratch Pad)

### 2.1 The model

The **Scratch Pad** is a folder that vc creates and manages in the user data directory, `<data>/scratchpad/`. It is laid out like a project:

```
<data>/scratchpad/
  vibranium.config.yaml        # environments (profiles), vars, auth definitions; seeded by vc
  services/<collection>/<collection>.api.yaml   # saved requests, one file per collection
  .vibranium/history.db        # Scratch Pad history (the engine's normal place)
```

The seeded config is written once with `create_new`, so it is never overwritten:

```yaml
# Your Scratch Pad: requests saved without a project. Vibranium manages this folder.
syntaxVersion: 2
project: {name: Scratch Pad}
profiles:
  - id: local
    default: true
secrets: {provider: keychain}   # see Q3
```

Why a project-shaped folder and not a new store:

- **No new format.** Saved requests are api YAML, environments are profiles and auth is `auth:`. Every engine path (templates, pipes, auth types, redaction, history, streams, GraphQL) works with zero changes.
- **Save to project is a copy**, not a conversion.
- **Bruno and Insomnia's Scratch Pad set the precedent** for local, account-free, file-backed collections.

**The user never creates it and never sees it called a project.** The UI calls it "Scratch Pad". Test spaces treat it as "no project".

**Which root is open:**

| Situation | Engine root | `GetProject` |
| --- | --- | --- |
| Inside a project | the project | `configured: true, scratchpad: false` |
| Desktop, no project open (first launch, or the last project is missing) | Scratch Pad | `configured: true, scratchpad: true` |
| `vc ui` with no project found and no `--project` | Scratch Pad | `scratchpad: true` |
| `vc ui --project <dir>` on a folder with no config, or desktop **New Project…** | that folder (D716) | `configured: false` → Get started, as today |

### 2.2 Where project-free state lives

`<data>` is the folder Tauri's `app_data_dir()` gives for the bundle id `io.github.v007m.vibranium` (D1607). The desktop's `state.json` (D1595) and the Scratch Pad therefore share one folder, and `vc ui` finds the same Scratch Pad:

| OS | `<data>` |
| --- | --- |
| macOS | `~/Library/Application Support/io.github.v007m.vibranium` |
| Linux, BSD | `$XDG_DATA_HOME/io.github.v007m.vibranium`, else `~/.local/share/io.github.v007m.vibranium` |
| Windows | `%APPDATA%\io.github.v007m.vibranium` |

The folder is created `0700` on Unix. The user config stays `~/.config/vibranium/config.yaml` (D129): it holds preferences and globals, not data.

| State | Where | Notes |
| --- | --- | --- |
| Request history | `<data>/scratchpad/.vibranium/history.db` | The engine's normal history (`history.rs:23`). It is redacted as usual (D542), and retention follows `history:` in the Scratch Pad config. Each workspace (a project or the Scratch Pad) keeps its own history, as Postman workspaces do |
| Saved requests | `<data>/scratchpad/services/<collection>/<collection>.api.yaml` | A collection is an api file and a request is an api. A folder inside a collection is a deeper path (`services/github/repos/repos.api.yaml` → file ID `github.repos`), as in projects |
| Environments | `profiles:` in the Scratch Pad config, each with `vars` | `local` is seeded. Stacked layers (D504) work as in projects |
| Globals | `vars:` in the user config | Already a settings layer under every project and the Scratch Pad (`user_config.rs:11`). The picker shows them as "Globals" and edits them on Settings › Your settings, which is already project-free |
| Auth | `auth:` definitions in the Scratch Pad config, used by name from an api (`auth: <id>`) or a collection (file-level `auth`) | The Auth sub-tab creates and edits them (§3.4). A scratch tab picks one by name, so `AdhocCall.auth` stays a name (D541) |
| Secret values | OS keychain, service `io.github.v007m.vibranium.scratchpad`, read by a new `keychain` secrets provider. YAML holds only `${secret.NAME}` | See Q3. A value is written through `SetSecret`, which only the Scratch Pad accepts and which is write-only: values are never read back to the page. D247 is unchanged for projects. On Linux the kernel keyring keeps a value for the login session only; `vc secrets` and Settings say so (`ListScratchpadSecretsResponse.lifetime`, D1755) |
| Cookies | **No persistent jar in v1.** The response's Cookies tab parses `Set-Cookie`. To send a cookie, use a `Cookie` header, a var, or an auth's `apply.cookies` | vc's model is explicit state, and a jar would leak across environments. If a jar is wanted later it goes in `<data>/scratchpad/.vibranium/cookies.db` behind a `CookieJar` port, with one jar per environment |
| Open tabs | `localStorage` key `vc.client.tabs:<workspace>`, where the workspace is `scratchpad` or a hash of the project root | Stores each tab's identity (api full ID, or a scratch tab's method, URL, query, header names, body text and title) plus pinned and active state. **Header, query param and form field values named like a credential, by the engine's own rule (`vc_model::credential()`: a mark such as `token`, `secret`, `password`, `apikey`, `signature`, `credential`, `authoriz`, `session`, `cookie`, `jwt` or `bearer` anywhere in the name, the name `key` or a last word `key` but after a data key's word (`client-key`, not `sortKey` or `idempotency-key`; D1797), or `auth`, `sig`, `pwd` or `sid` as a word of it, so `X-Auth` too; D1787), are dropped, and so is such a param's value in the URL's query or fragment (`?access_token=` is kept empty) and any `user:pass@` before the host (D1711). A JSON body's and the GraphQL variables' fields so named are emptied at any depth, reformatted only when one was, and a `name=value` pair so named in other body text keeps its name with an empty value (D1756). A GraphQL query's argument or input field so named keeps its name with an empty literal (`login(password: "")`), the rest of the query as typed (D1800).** Kept tabs open once the apis read; while they fail to read, nothing is opened or written back, and only an api tab whose api is gone is dropped after a read (D1782). The desktop keeps its port (D1593), so the origin and storage survive restarts. `vc ui` uses 7420 by default |
| Layout prefs | `vc.ui.client` (existing) | Unchanged (`layout.svelte.ts`) |

### 2.3 Launchers

**Desktop.** This changes the desktop PR 7 plan (lifecycle, state and projects) and the current skeleton:

- `main.rs`: drop the startup picker and `DesktopError::NoFolder`. The order is:
  1. a folder argument (`vc-desktop <folder>`, a file-open or a deep link);
  2. otherwise the last place opened, from `state.json` (`last: "scratchpad" | <path>`), if it still exists (Q5);
  3. otherwise the Scratch Pad.
- Lifecycle: `Serving { place: Place, port }` with `Place::Scratchpad | Place::Folder(PathBuf)`. Switching to and from the Scratch Pad uses the existing switch: ask if runs are in flight, stop gracefully, rebind on the same port (D1594).
- Menus (D1598): File gains **Scratch Pad** at the top, then Open Project… (⌘O), New Project…, and Open Recent, with the Scratch Pad pinned first in that list too. The tray's Open Recent matches.
- `serve::engine(place)`: `Place::Scratchpad` → `EngineBuilder::scratchpad()`, otherwise as today.

**`vc ui`.** `project::locate_or_start` decides as follows:

- A project is found: unchanged.
- No project and no `--project`: build `EngineBuilder::scratchpad()`. stderr says `vc ui: no project here; the Client opens on your Scratch Pad (~/Library/…/scratchpad)`.
- `--project <dir>` given with no config: keep D716 (serve that folder for Get started), because the user named the folder.

See Q2.

**Web UI.**

- `ProjectStatus` gains `scratchpad` and `shell` (`browser | desktop`) from `GetProject`.
- `needsProject(path)` becomes `needsProject(path, status)`. It holds on non-Client views when `configured === false || scratchpad`.
- The env pill becomes the environment picker (§3.6) in every space.

### 2.4 Test spaces with no project

Tests, Runs (overview, all runs, load, schedules) and Agents, plus Settings › Project (Config, Alerts, Plugins), show one empty state in the card. It follows D609, D658 and D759 (icon, Title2, caption, at most two buttons, one centred column):

- **Title:** "Tests need a project".
- **Caption:** "A project is a folder with `vibranium.config.yaml`: your apis, tests and runs, kept in git. The Client works without one."
- **Buttons:**
  - Desktop: **Open project…** (secondary) and **New project…** (primary).
  - `vc ui` in the Scratch Pad: the copyable commands `vc ui --project <folder>` and `vc init`. There is no "Try the demo": the demo stays refused in the Scratch Pad (D1710).
  - `vc ui` in an unconfigured folder: today's Get started (D731), with Set up this folder and Try the demo.
- **Link:** "Back to the Client (⌘1)".

The rail is unchanged, so a test-focused user always sees Tests and Runs one click away (§3.10).

**How a page button reaches the desktop shell (Q4).** D1597 says the page cannot call the shell. I propose a narrow one-way request through the server, mirroring D1613's `run_notices`:

```proto
rpc RequestShell(RequestShellRequest) returns (RequestShellResponse);
message RequestShellRequest {
  ShellAction action = 1;          // OPEN_PROJECT, NEW_PROJECT, OPEN_SCRATCHPAD, OPEN_RECENT
  optional uint32 recent = 2;      // an index into GetProject.recent, never a path
  optional string then_view = 3;   // a D1602 view; validated against the same registry
}
```

- The launcher hands in `EngineApi::shell_requests(mpsc::Sender<ShellRequest>)`. It uses `try_send`, so a full channel is `resource_exhausted`.
- With no sender (`vc ui`, `vc sdk serve`) the RPC is `unimplemented`, and the UI shows commands instead of buttons.
- The page never sends a path. The shell shows its own native picker or confirm, as for a deep link.
- `GetProject` gains `recent` (name, plus a path shown with `~`), filled by the launcher, so the welcome state can list recent projects.

### 2.5 Save to project

- **From a project session** (desktop or `vc ui`): Import (sidebar ⊕ › Import) gains the source **Scratch Pad**. It is `Import{kind: "vibranium", source: "scratchpad:<fileId>"}`, or `"scratchpad:"` for every collection.
  - The engine resolves the `scratchpad:` prefix itself against `<data>/scratchpad`, by file ID only (`[a-z0-9.-]`, like every file ID). It is the only read outside the root, and it is read-only.
  - As built (D1709): the importer reads the api file that the engine's fetcher parsed with `vc-parser`, so no crate edge is added. Each api keeps every key as written through `DraftApi.extra`, and carries each file-level key the way the file applies it (D1751): `type`, and `auth` (the api's own replaces the file's whole, D1752) when it has none; `headers`, `vars`, `tools`, `ai` (on `http` and `sse` apis), `sse` (on `sse` apis) and a plugin type's block under its own keys; the file's `beforeRequest` and `afterResponse` before its own; `graphql.path` or `jsonrpc.path` as the `path` of an api of that type that sets none. A file key no api can hold refuses the import, naming it (`profiles`, `grpc`, any other), except `graphql.schema` and `source`, which change nothing an api sends and are left out with a note naming the key (D1757). The engine places the apis with the recorded import, which merges them into the api file whose base URL matches or makes a new one; a copy never reuses an api there, so one with the same method and path is written beside it under a fresh ID with a note (D1754). An `auth` the project lacks, as a name or as `use`, is dropped with a note (D1752); the project's auths are read from its config's text, so a project that does not compile keeps those it defines (D1785). A value written out under a credential's name, at any depth of a key that sends something (header, query, vars, body, `auth.vars`, `cookies`, `graphql.variables`, `jsonrpc.params`, an `exchange`'s `send`), becomes `${secret.…}` (D1730, D1753); a check (`expect`, `saveOn`, an `exchange`'s `receive`) is copied as written (D1759). The config's vars are read under its default profile, so a base URL set in an environment is lifted, and every other config var the apis read goes into the project's config unless it sets that var already, when a note says the project's value is read (D1758). So do the vars and secrets the base URL reads past its leading var, which move into each api's `path`, and those the origin's value reads, each with what it reads in turn (`${var.apiUrl}/${var.version}` takes `version`, `apiUrl: https://${var.region}.api.test` takes `region`; D1784). That config is the one at the root above the path's first `services/` folder, so a service named `web-services` finds it (D1777). Every secret an api reads in a template is declared, `${ secret.KEY | trim }` and `${default(secret.KEY, '')}` as much as `${secret.KEY}` (D1778). With `--operation`, a collection none of whose apis it names is passed over whole, never refused, and adds no secret or note, not even its base URL's (D1791, D1793); an entry that names no api refuses the save, naming it, even when another matches (D1792). A `query` or `save` with a value that is not text (`{$cel: …}`, a list, a number) is copied as written (D1794), an api of a type that takes no `path`, `method` or `query` (a plugin's `type: kv`) gets none, read from the type table (D1795), and a var copied into the config keeps its kind (`retries: 3`, `debug: true`; D1796).
  - The wizard's existing steps then run: Filter (pick requests), Map (service and file; the base URL is lifted to `${var.baseUrl}` as D760's `suggestedSetup` does), Secrets (literal values found become `${secret.NAME}` through the importers' `secret.rs`), Also create (tests from a request's `expect`), and Review (a diff of every file, then write with the digest).
- **From the Scratch Pad session:** the request's **⋯ › Save to project…** works as follows.
  - Desktop: it sends `RequestShell{OPEN_PROJECT or OPEN_RECENT, then_view: "/client?import=scratchpad&only=<fileId>%23<apiId>"}`. After the switch the window opens that view, and the import wizard starts preselected on that one request: `Import{kind: "vibranium", source: "scratchpad:<fileId>", only: ["<fileId>#<apiId>"]}`, so the preview lists it alone (`only=<fileId>` alone still offers the collection). It only navigates; the user still reviews and writes (D1602's rule).
  - `vc ui`: a dialog explains "Open the project (`vc ui --project <folder>`), then Import › Scratch Pad", with Copy.
- **Moving.** After a successful write, the wizard offers "Remove these from the Scratch Pad". That is a second step, so nothing is lost if the write fails.
- **Unsaved scratch tabs inside a project** keep D760's **Save** (⌘S) path: a one-entry HAR merged into the api file for its host, with setup first if the folder has no config.
- **The `vibranium` importer is also `vc import vibranium <file.api.yaml>`**, which copies apis between projects. That second use is why it is an importer (YAGNI).

### 2.6 What changes, crate by crate (minimal)

No new trait. Every addition is an adapter entry, a builder method or an additive proto field.

| Crate | Change | Why it is allowed |
| --- | --- | --- |
| `vc-adapter-system` | `UserData::default_path(&dyn Environment) -> Option<PathBuf>` beside `UserConfig::default_path`. `scratchpad::ensure(&Path) -> io::Result<PathBuf>` makes the folder (`0700`) and seeds the config with `create_new` | Adapters do I/O. It reads the `Environment` port for `HOME`/`XDG_DATA_HOME`/`APPDATA` |
| `vc-adapter-secrets` | `KeychainSecrets` over the existing `Keychain` port, registered as `keychain` beside `SecretProviders::standard` by the engine of the Scratch Pad only, so a project's config cannot name it (D1786), under service `io.github.v007m.vibranium.scratchpad` (account = secret name). `OsKeychain` already exists (`keychain.rs`) | Secrets providers are a registry (hard rule) |
| `vc-adapter-importers` | `VibraniumImporter` (`vibranium`): api YAML text → `ImportDraft`, with method, path, headers, query, body, auth name, vars and expect. It goes through `secret.rs` and `naming.rs` like the others | Importers are a registry (`registry.rs`) |
| `vc-engine` | `EngineBuilder::scratchpad() -> Result<Self, EngineError>`, plus `user_data(dir)` to override the folder (tests, launchers); the `Place` is kept on `Engine`. `ProjectInfo.scratchpad`. `Init` and `Demo` are refused in the Scratch Pad (`EngineError::Setting`, help "open or create a project folder"). `Import` resolves `scratchpad:` sources through a second `FsSources` that only the builder names. `set_secret(name, value)` (Scratch Pad only, keychain only). `explain_api` accepts an `AdhocCall` | Only `EngineBuilder` names adapter types (hard rule). Compiler and planner untouched |
| `vc-contracts` (proto) | `GetProjectResponse`: `scratchpad = 7`, `shell = 8` (enum), `recent = 9`, `active_profiles = 10` (`vc ui --profile`, D1729). `ExplainApiRequest.adhoc = 6`. `SetSecret` and `RequestShell` RPCs. All additive | — |
| `vc-server` | `project_rpcs` fills the new fields; `EngineApi::shell_requests(Sender)` and `EngineApi::shell(ShellKind)`; a `SetSecret` thin adapter | Same pattern as D1613 |
| `vc-cli` | `locate_or_start`: no project and no `--project` → `EngineBuilder::scratchpad()` | — |
| `vc-desktop` (`s/desktop`) | `Place`, startup without a picker, Scratch Pad in state, menus and recent; handles `ShellRequest` | — |
| `web/` | §3 | — |
| `vc-mcp`, `vc-tui` | No change. MCP sees whichever root the server holds, so an agent connected to the desktop sees the Scratch Pad when it is open | — |

Hard rules check:

- Core crates (model, compiler, planner, executor) are untouched, and the compiler and planner stay pure.
- No new global or static. No locks: keychain access goes through the existing port.
- The page never sends a filesystem path, either to `RequestShell` or to `scratchpad:` sources.
- Each new function stays within 40 lines and 3 parameters. `Place` is an enum matched in one place.

### 2.7 Security

- The Scratch Pad folder is `0700` and lives in per-user data. Secret values sit in the OS keychain and never in YAML or on the page. `SetSecret` is write-only and refused outside the Scratch Pad. `vc secrets set` reads nothing at a terminal whose echo it could not turn off, whether its state could not be read or the change failed (D1798).
- Redaction is unchanged. `Authorization`, `Cookie`, `Set-Cookie` and `${secret.*}` values are masked in history and output.
- `scratchpad:` import is read-only, by file ID, at a path fixed by the engine, so there is no traversal.
- `RequestShell` takes an enum, an index and a view that is checked against D1602's registry. It never runs, writes or sends anything, and every action shows native UI first.
- Tab persistence drops credential-like header values (§2.2).
- The macOS keychain prompt (desktop design §4.8) applies to the `keychain` provider as well: an unsigned build asks once per rebuild.

---

## 3. Design 2: a REST-client-style Client (Client v3)

### 3.1 What the common clients share

| | Sidebar | Request bar | Request sub-tabs | Response | Env | Code |
| --- | --- | --- | --- | --- | --- | --- |
| Postman | Collections, Environments, History (+ APIs, Mocks) | method ▾, URL, Send ▾, Save | Params, Authorization, Headers, Body, Scripts, Settings | Body (Pretty, Raw, Preview, Visualize), Cookies, Headers, Test Results; status, time, size at right | dropdown top right, eye for quick look | `</>` side panel |
| Insomnia | Collection tree; env at top of sidebar; Scratch Pad | method ▾, URL, Send | Params, Body, Auth, Headers, Scripts, Docs | Preview, Headers, Cookies, Tests, Timeline; status, time, size | sidebar dropdown, manage dialog | Generate code |
| Bruno | Collections (folders on disk), tabs | method ▾, URL, → | Params, Body, Headers, Auth, Vars, Script, Assert, Tests, Docs | Response, Headers, Timeline, Tests | top right per collection | Generate code |
| Hoppscotch | Collections, Environments, History (right rail) | method ▾, URL, Send, Save | Parameters, Body, Headers, Authorization, Pre-request, Tests | status, time, size; Body (JSON, Raw), Headers, Test results | top bar select | Code snippet |
| HTTPie desktop | Spaces, collections, history; tabs | method ▾, URL, Send | Params, Headers, Auth, Body | Body, Headers, Meta | env select | Copy as HTTPie or cURL |
| Thunder Client | Activity (history), Collections, Env | method ▾, URL, Send | Query, Headers, Auth, Body, Tests, Pre Run | Response, Headers, Cookies, Results; status, size, time | env select | `{}` code |

**The common core** I adopt:

- A left tree of collections with a history list.
- Request tabs across the top, each with a method badge, a dirty dot and a close button.
- A method dropdown, the URL, a primary Send and a secondary Save.
- Request sub-tabs ordered **Params, Headers, Body, Auth**, then extras (vars, tests or scripts).
- A response header line with **status, time and size**.
- Response tabs **Body (Pretty/Raw/Preview), Headers, Cookies**, then a timeline and tests.
- An environment select at the top right, with a manage dialog.
- A code export panel.
- Side-by-side panes on wide screens, stacked on narrow ones.

### 3.2 Layout

```
┌rail┬ sidebar ──────────────────┬ top row: [GET List users ×][POST Create ●×][+]      ENV ● local ▾   ⌕ ⌘K ┐
│ ⇢  │ ▣ Scratch Pad ▾            │┌ request card ─────────────────────────┐┌ response card ───────────────┐│
│ ▤  │ ⌕ Filter requests      ⊕   ││ [GET ▾][https://api…/users?page=2  ]  ││ 200 OK · 142 ms · 1.8 KB · h2 ││
│ ▶  │ COLLECTIONS                ││ [Send ⌘↵ ▾] [Save ⌘S] [</>]           ││ (Body)(Headers 12)(Cookies 1) ││
│ ⚇  │  ▾ example-api        3    ││ (Params 1)(Headers 2)(Body)(Auth)     ││ (Timeline)(Checks 2/2)        ││
│    │     GET  List users        ││ (Vars)(Checks)                        ││ [Pretty|Raw|Preview] ⌕ filter ││
│    │     POST Create user       ││  ☑ page      2                        ││ { "page": 2,                  ││
│    │     DEL  Delete user       ││  + Add parameter                      ││   "data": [ … ] }             ││
│    │  ▸ github             5    ││                                       ││                               ││
│    │ HISTORY            Today   ││                                       ││                               ││
│ ⚙  │  GET  /users   200  10:42  │└───────────────────────────────────────┘└───────────────────────────────┘│
└────┴────────────────────────────┴ status line: vc 0.3.0 · Scratch Pad · history 214 calls ───────────────────┘
```

- **Sidebar header** is a workspace switcher showing "Scratch Pad" or the project name with ▾.
  - Desktop: Scratch Pad, the recent projects, Open project…, New project… (through `RequestShell`).
  - `vc ui`: shows the root and a "How to open a project" item.
- **Sections:** Collections and History. Each folds and is remembered (D515, D528). The Flows section goes.
- As built (D1712): the browser's switcher has one item, "How to open a project…", and the ⊕ menu has New request and Import HAR… until Save request lands.
- **The ⊕ menu** offers New request (⌘T), New collection, and Import… (cURL, OpenAPI, Postman, Bruno, `.http`, HAR, and Scratch Pad when in a project).
- As built (D1719): New request, New collection…, Import HAR… and, in a project, Import from the Scratch Pad…; the other importers stay in `vc import` and the Tests space for now.
- **The top row keeps D503/D514:** tabs, the env picker and search. Search is the palette, which also searches request names and URLs.
- **The request and response cards** sit side by side when the card container is wider than 1100 px and stack below that. The orientation menu stays (`layout.svelte.ts`).
- **The status line** keeps version and branch (D514), and shows "Scratch Pad" in place of `vc check` when there is no project.

### 3.3 Mapping vc concepts

| REST-client word | vc concept | Notes |
| --- | --- | --- |
| Collection | an api file (`services/<svc>/<svc>.api.yaml`) | Grouped by service. A deeper file is a sub-folder |
| Request | an api (`<fileId>#<id>`) | Its name is the api's `name`. Rename in place (D500) changes `name`, never the `id` |
| Unsaved request | a scratch tab, sent as `AdhocCall` | Saving makes it an api |
| Collection base URL | the file's `baseUrl` | Shown read-only above Params as "Base URL ${var.baseUrl} = https://…" |
| Environment | a profile | Layers stack (D504). The picker writes nothing; the profile is per session, as the palette's `profile:` commands already do |
| Environment variable | profile `vars` | — |
| Globals | user config `vars` | Lowest layer (D129) |
| Collection variables | file `vars` | Shown under Vars as inherited |
| Request variables | api `vars` (declared defaults) plus call-level `--var` | The Vars tab appears only when the api declares vars or the user adds one |
| Auth (inherit, none, type) | file-level `auth`, api `auth`, config `auth:` definitions | §3.4 |
| Tests / assertions | the api's `expect` (and `save`) | Labelled **Checks**, the last sub-tab, optional |
| Pre-request / post-response scripts | hooks | Not shown in v1. A request that has hooks shows a read-only note with a link to the file in Tests › Editor |
| Cookie jar | none in v1 | §2.2 |
| Code snippet | `Explain` → curl; `vc call`; the api YAML | §3.7 |
| History | `adhoc` runs (D542) | Re-open now restores headers, query and body from the masked exchange. Masked values come back empty and are flagged |

### 3.4 Request pane

**Request bar**, left to right:

- **Method or type.** One capsule select: GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS, then a divider, then GraphQL, SSE and WebSocket. This merges today's separate type select (`RequestBar.svelte:71-77`). gRPC and JSON-RPC are greyed as coming (ui.md §4).
- **URL.** `${var}` tokens are highlighted. Hovering one shows the resolved value (masked if secret) and its layer, from `ExplainApi` (or the adhoc form of it). Pasting a cURL command into the URL imports it into the tab (Postman, Hoppscotch and Insomnia all do this) through the existing `curl` importer in preview mode, with no write.
- **Send** (primary, ⌘↵) with ▾: Send and keep (skips cleanup), Send and download response, Copy as cURL.
- **Save** (secondary, ⌘S) with ▾: Save as…, Save as test…, Save to project… (Scratch Pad only), Review changes….
  - In an api tab, ⌘S writes the pointer edits straight away through the guarded `EditFile` (digest checked, comments kept) and shows a toast: "Saved to services/github/github.api.yaml".
  - A conflict shows today's Reload banner (`RequestPanel.svelte:57-67`).
  - Review changes… opens today's diff dialog (`SaveDraftDialog`).
  - In a scratch tab, ⌘S opens **Save request**: name, collection (an existing one or a new one named from the host), and Save. It uses D760's HAR merge, and in the Scratch Pad it never needs setup.
- **`</>`** toggles the code panel.
- As built (D1715): Copy as cURL copies at once; Send and keep is for api tabs; Save as… is for a scratch tab to a full URL; Save to project… needs a saved request. Paste cURL and the hover value come later.

**Sub-tabs**, the same for scratch and api tabs. This replaces both `ScratchPanel` and `RequestPanel`'s lists:

1. **Params.** Query rows (on, name, value, description), then path params when the path has `{id}`. Editing rows rewrites the URL and the reverse, as Postman does.
2. **Headers.** "This request" rows, then **Inherited** rows, read-only with their source (collection, config, profile or auth; from `ExplainApi.headers`), collapsed to a count by default. A lock button on a value stores it as a secret (Scratch Pad: keychain via `SetSecret`; project: copies the `${secret.NAME}` reference and opens Settings › Secrets to declare it).
3. **Body.** A segmented mode: None, JSON, Text, Form, Multipart, Binary, GraphQL. JSON gets a code editor with formatting and `${…}` highlighting. GraphQL gets query and variables editors. Multipart and Binary (`$file`, `$base64`) are only available in a saved request, because the ad hoc body refuses `$` forms (`adhoc.rs:127-136`). A scratch tab shows them disabled with "Save the request to send files".
4. **Auth.** A type select: Inherit (the collection's) · None · then each auth definition by name · then **New auth…** (Bearer, Basic, API key, OAuth 2, AWS SigV4, client certificate, …, from the registry).
   - New auth… writes a definition into the Scratch Pad config (in a project it opens Settings › Auth).
   - The selected definition's fields show read-only, with secrets as `${secret.NAME} · stored` / `· missing`.
   - **Test auth** uses `TestAuth` (exists).
5. **Vars.** Shown only when the api declares vars or the user adds one. Call-level `name=value` rows over the inherited layers (`VarsPanel` exists).
6. **Checks.** The api's `expect`, edited with `ChecksEditor`. In a scratch tab it reads "Save the request to keep checks with it" and offers status and body checks that apply to this send only.

**Gone from the request pane:** the Options tab (its one checkbox is Send and keep) and the Expect label.

As built (D1717): the api and scratch cards stay two files sharing the sub-tab parts; Vars shows once used; a scratch body has None, JSON, Text, Form and GraphQL, with Multipart and Binary disabled; a scratch tab's Checks says to save first. The header lock and New auth… were deferred (D1726) and are now built (D1842–D1845):

- **Header lock (D1842).** A Lock button sits on each header row whose value is typed (not empty, not masked, no `${…}`), in both tab kinds (in a project, api tabs only, D1861). It asks for a secret name, suggested from the header's (`x-api-key` → `X_API_KEY`). In the Scratch Pad the value goes to the keychain through `SetSecret` and the row reads `${secret.NAME}`. In a project the name is declared in `.env.schema` when the api tab saves and the saved edits still read it, and taken back out if the save fails, so a tab discarded unsaved declares nothing (D1861; one guarded write, no value, and only when the project has a schema); the row reads the reference, the value is dropped, the reference is copied, and the line under the rows names Settings › Secrets, which shows whether it has a value; the Client neither opens nor links it, which would lose an api tab's unsaved edits (D1842). While the value is kept the dialog stays open: Cancel is off, Close and Escape are ignored (D1851), and the Client's chords do nothing while any dialog is open (D1862). A name whose value the Scratch Pad already stores is refused, so no value is replaced unseen; Your settings › Scratch Pad secrets replaces one (D1843, D1859). A credential-named row whose value is only a `${secret.NAME}` reference is kept with its tab (D1845). The reference goes into the row as the rows are once the secret is kept; when they were read again meanwhile, nothing is touched and the line says where to put it (D1858).
- **New auth… (D1844).** The last entry of the Auth select opens a form: a type (Bearer, Basic, API key, OAuth 2 client credentials, AWS SigV4, client certificate; `web/src/lib/client/authKinds.ts`, keyed by the config's `type`), a camelCase ID no auth of the config has (not `none`, D1863), and that type's fields. Each secret field takes a name (`<ID>_<FIELD>`, editable) and, in the Scratch Pad, its value (a password field; a text area for PEM). The secrets are kept first (`SetSecret` declares each name, so the guard sees it), then one guarded `EditFile` of `vibranium.config.yaml` adds the definition. Which edit is read from the config parsed as YAML (the editor's grammar from `@codemirror/lang-yaml`, `configShape.ts`): an item at `/auth/-` when `auth` is a block list (its key plain or quoted) or an empty flow list (`auth: []`); `/auth` set to a list when the config has none; and when the key holds nothing (`auth:`, `auth: ~`), that key removed first. A leading `---`, `%YAML` directive or closing `...` is read past; an empty or comments-only config gets "The config holds nothing yet; write its settings in the editor first." (D1860). An existing list is never replaced; a flow list with items (`auth: [{…}]`, a JSON config with auths), which the engine cannot add to, is refused with "auth is written as a flow list; write it as a block list to add here.", as is a key holding anything else (D1848). An alias (`auth: *list`, `http: *base`) is never edited through: "http is an alias; edit it in the editor."; a value with an anchor or a tag is read as the value (D1854). Before any secret is kept, Add waits for the config to be read, the ID (and `<ID>Cert`) is checked against every ID the config holds, a SigV4 region or service written as text must be lowercase letters, digits and `-` (V2316), and the edits are previewed by `EditFile` without writing (D1848), the guard reading `.env.schema` with the names about to be kept (`declaring`, D1850). While it adds, the form stays open (Cancel off, and the shared `Dialog`'s `closable` off, so Close and Escape do nothing) and works on a copy taken when Add was pressed (D1851). A failure part way through keeping the secrets names those already kept, and trying again does not refuse them (D1849). In the Scratch Pad a secret field whose name the keychain holds, left empty, uses the stored secret ("Stored; leave empty to use it"), while a value typed for it is refused; so a failed add names what was stored and the next try uses it, with no memory between forms (D1856). In a project the names a failed add declared are taken back out of `.env.schema`, since a declared secret with no value stops every run (D1857), but only while the schema is as that add left it; otherwise the error names what stays declared (D1864). A project whose config is `vibranium.config.json` gets a note to add the auth in the editor, as the pointer edits need block YAML (D1853). In a project an optional secret field (SigV4's session token) is written only once it is given a name (D1846). A client certificate adds an `http.tls.clients` entry `<ID>Cert` (a config's IDs are unique across kinds, V2001) holding the certificate and key as secrets, and an `mtls` auth naming it. The auth list is read again and the new auth picked. In a project the same form writes the project's config, its secret names declared in `.env.schema` and their values left to `.env` or the provider (D247); Settings › Auth cannot create one. Other auth types are written in the config.
- **The port.** The Client route builds `ClientSecrets`: a `SecretSink` (`web/src/lib/client/secretSink.ts`, `sinkFor`) that is the keychain sink in the Scratch Pad and the `.env.schema` sink in a project, and the config port. Until the shell says which the workspace is (loading, or failed), there is none, so neither Lock nor New auth… shows (D1847). `ClientScreen` hands it to both cards, which give it to the headers' `RowsEditor` and to `AuthPane`.

### 3.5 Response pane

- **Header line:**
  - a status chip in the status colours, with a text label as well (never colour alone);
  - time;
  - size;
  - protocol;
  - badges: retried, auth refreshed, redirected ×n;
  - at right, ⋯ with Copy body, Save body to file…, View raw exchange, View vc output, Show last response (D501).
- **Tabs:**
  - **Body.** A Pretty / Raw / Preview segmented control. Pretty is `JsonTree` for JSON (XML is pretty-printed text). Raw is the text. Preview shows HTML in a sandboxed `srcdoc` iframe without `allow-scripts`; image preview waits for a CSP decision on `img-src blob:`. Above the body sits the JSONPath/CEL filter (ui.md §4). Click-to-check stays (D562): select a value, then Add check or Save as var.
  - **Headers.** A table with a count, and Copy.
  - **Cookies.** Name, value, domain, path, expires and flags, parsed from `Set-Cookie`. A quiet line says "Vibranium keeps no cookie jar; add a Cookie header or a var to send one."
  - **Timeline.** `Waterfall` (DNS, connect, TLS, wait, download), then the engine's events (redirects, retries, auth refresh, signing), then the request as sent and the response head. This absorbs today's Timing and Output tabs.
  - **Checks.** n/m passed, and the saved values. It shows only when the request has checks or saves. This absorbs today's Checks and Saved tabs.
- **Before the first send:** the empty state "Send the request to see the response", with ⌘↵ shown as text (D501).
- As built (D1718): ⋯ holds Copy body and Save body to file…; Timeline carries vc's own text; View raw exchange and Show last response come later.
- As built (D1725): when the call ran checks, the header line says their verdict once, in the checks chip (`checks pass` or `n failed`), and leaves off the engine's `api expect passed` (or `failed`). A call with no written `expect` still has the api's default `status: 2xx` check, so its chip reads `checks pass`.

### 3.6 Environment picker

The env pill in the top row (D504) becomes a popover button. This is the first time the D504 popover is built: today the pill is a link (`TopBar.svelte:72`). The popover holds:

- **Search** "Find an environment".
- **The list of profiles**, each with its tint dot and name. A ✓ marks the active one and a "default" caption marks the config's default. A profile named `prod*` shows the LIVE · PROD treatment (D504).
- **No environment**, available only when the config has no profiles (a project folder before init).
- **Active variables:** a compact table of the active environment's vars (name, value masked if secret, layer). Each row has an edit pencil that opens Manage at that var.
- **Layers:** "Add layer ▸" to stack another profile on top, shown as chips (`dev + euWest`) with ×.
- **Globals:** a count and "Edit in Your settings".
- **Actions:** Manage environments… (a dialog: environments as columns and variables as rows, like Postman's and Bruno's; add or rename an environment; secret cells use `${secret.NAME}` with a lock), and Explain merged config (`ExplainConfig`).

- As built (D1721): the pill is a button showing the main profile and its layers (`dev + euWest`), red for a `prod*` profile. Picking a profile keeps the popover open, so its vars show at once; Escape, a click outside or ⌘E closes it. The vars and Globals come from one `ExplainConfig` under the active profiles; Explain merged config opens them all in a dialog. Every Client send, explain and stream goes under the active profiles. They start on the ones `vc ui --profile` named (`GetProject.active_profiles`), else the config's default; a reload keeps the pick while it exists (D1729). "No environment" is the empty state, with Set up this folder. Manage environments… (D1722) is a grid: variables as rows; All (the config's `vars`) and each profile as columns, each header a name field; Add variable and Add environment; one guarded `EditFile` on Save, then the file is read back. A masked secret, or a value set outside the profile's own `vars`, shows locked. Removing an environment stays in Settings › Config.

Manage writes the config through the guarded `EditFile` pointer edits, the same path Settings › Config uses (`web/src/lib/settings/configEdits.ts`). Only a name added or changed in the dialog is checked, so an odd name already in the file never blocks a save (D1783). Only a cell that differs from its stored value is written, trimmed, so an untouched `"v1 "` keeps its space (D1799). In a project the same dialog edits `vibranium.config.yaml`. Shortcut: ⌘E opens the picker.

### 3.7 Code export

The `</>` panel slides in over the right edge of the response card at 360 px. It has a segmented control: **cURL · vc call · YAML**.

- cURL comes from `ExplainApi` (now also for an `AdhocCall`). Credentials show as `${secret.NAME}` placeholders, and "Include credentials" is off and resets after each copy (ui.md §4).
- `vc call` gives the command line.
- YAML gives the api entry exactly as Save would write it.
- Copy is the only action.
- As built (D1716): the cURL always has placeholders, since the engine's never holds a credential; "Include credentials" waits until it can. A scratch tab's `vc call` says to save it first.

### 3.8 Keyboard

| Action | Desktop | `vc ui` in a browser | Notes |
| --- | --- | --- | --- |
| Send | ⌘↵ | ⌘↵ | Exists (`RequestBar.svelte:57-62`) |
| Save | ⌘S | ⌘S | Browsers let a page take ⌘S |
| Focus URL | ⌘L | ⌘L | Chrome lets a page take ⌘L. Selects the URL text |
| New tab | ⌘T | ⌥T | Chrome reserves ⌘T, ⌘W, ⌘N and ⌃Tab |
| Close tab | ⌘W | ⌥W | Asks first when the tab is dirty |
| Reopen closed tab | ⇧⌘T | ⇧⌥T | Up to 10 |
| Next or previous tab | ⌃Tab, ⌃⇧Tab | ⌥], ⌥[ | — |
| Tab 1–9 | ⌘1–⌘9 is taken by spaces (D512), so ⌥1–⌥9 | ⌥1–⌥9 | — |
| Environment picker | ⌘E | ⌘E | — |
| Code panel | ⌥⌘C | ⌥⌘C | — |
| Command palette | ⌘K | ⌘K | Exists |

- `GetProject.shell` tells the page which column applies.
- Tooltips, the palette and the Help page (D764) show the chord that works where you are. Off Apple platforms Ctrl replaces ⌘ and Alt replaces ⌥ (D600).
- No page chord is a native menu accelerator (D1598).
- As built (D1714): chords are read by `KeyboardEvent.code`, so ⌥T works on a Mac; a dirty tab is an api tab with unwritten edits, and only it asks before closing.
- As built (D1728): in a text field, a text area or the code editor the ⌥-only chords (⌥T, ⌥W, ⇧⌥T, ⌥[, ⌥], ⌥1–⌥9) are left to typing, since on German or French Mac layouts ⌥5–⌥9 type brackets. The ⌘ and ⌃ chords work everywhere.
- As built (D1781): off Apple platforms a Ctrl+Alt chord (the code panel's Ctrl+Alt+C) is left to a text field too, since AltGr sends Ctrl+Alt on Windows (AltGr+C types `ć` on a Polish layout).

### 3.9 Empty states

All follow D609/D658: icon, Title3, caption, at most one button, centred, no box.

| Where | Title | Caption | Action |
| --- | --- | --- | --- |
| Client, Scratch Pad, no tabs (welcome) | "Send your first request" | "No project needed. Paste a URL or a cURL command." A large URL field with method sits inline. Below it: Import a collection (OpenAPI, Postman, Bruno, cURL, HAR), Open a project (desktop), and Recent requests (the last 5 from history). The mockup's "Try the demo" is left out: the demo is refused in the Scratch Pad (D1710) | Send |
| Client, project, no tabs | "Pick a request or start a new one" | "⌘T for a new request; your collections are on the left." | New request |
| Collections, empty | "No saved requests yet" | "Save a request with ⌘S to keep it here." | — |
| History, empty | "No requests sent yet" | "Every request you send is kept here, values redacted." | — |
| Response, before the first send | "Send the request to see the response" | "⌘↵" | Show last response (when history has one) |
| Test spaces, no project | "Tests need a project" | §2.4 | Open project… / New project… or commands |
| Env picker, no profiles (unconfigured folder) | "No environments" | "Environments live in `vibranium.config.yaml`." | Set up this folder |

### 3.10 Getting to Tests and Runs

- **The rail is unchanged** (D512, D513): Client, Tests, Runs, Agents, then Settings at the bottom, with ⌘1–⌘4 and ⌘,.
- The **Save ▾ › Save as test…** item (exists: `SaveAsTest`) and the Checks tab's "Open in Tests" link take a request into the test world.
- The response's Checks tab has **Run as test** when the request belongs to a test.
- **Flows move to the Tests space**, as a Tests › Flows view and route (`/tests/flows`) that reuses `FlowPanel` and `flow.svelte.ts` unchanged. This refines D251's placement only: the flow editor stays.
- A project session shows the same rail. In the Scratch Pad the test spaces show §2.4.

### 3.11 Reused or new

| Piece | Status |
| --- | --- |
| `ClientSession`, `CallTab`, `ScratchTab`, `ApiRequest`, `apiForm.ts`, `draft.svelte.ts` | Reused. `ScratchTab` gains `auth`, `bodyMode` and GraphQL fields. A shared `RequestModel` interface lets one pane serve both tab kinds |
| `RequestBar.svelte` | Reworked: merged method/type, Save split button, `</>` and ⌘L |
| `RequestPanel.svelte` + `ScratchPanel.svelte` | Replaced by one `RequestPane.svelte` with the six sub-tabs. `RequestForm`, `RowsEditor`, `VarsPanel` and `ChecksEditor` are reused |
| `ResponsePanel.svelte` | Reworked tabs (Body, Headers, Cookies, Timeline, Checks). `BodyView`, `JsonTree`, `json.ts`, `response.ts`, `wire.ts`, `Waterfall` and `CheckList` are reused |
| `ClientSidebar.svelte` | Reworked: workspace switcher, Collections (`GroupTree`, `apiGroups` reused), History (`HistoryList` reused; re-open restores the full request). Flows removed |
| `ClientTabStrip.svelte` | Reused, plus a dirty dot, pinning, middle-click close and persistence (`tabs.svelte.ts`, new) |
| `ClientScreen.svelte` | Slimmed: the flow mode leaves (→ `/tests/flows`) and dialogs stay |
| `CurlDialog.svelte` | Replaced by `CodePanel.svelte` (new) |
| `SaveDraftDialog`, `SaveAsTest`, `HarDialog`, `har.svelte.ts`, `recording.ts`, `SetupDialog` | Reused |
| `Split.svelte`, `layout.svelte.ts`, `LayoutMenu.svelte` | Reused |
| `StreamPanel`, `stream.svelte.ts` | Reused in the response card for SSE and WebSocket |
| `TopBar.svelte` env pill | Becomes `EnvPicker.svelte` (new) + `EnvManager.svelte` (new dialog) |
| `Onboarding.svelte` | Kept for unconfigured folders. A new `NeedsProject.svelte` serves the Scratch Pad |
| `SaveRequestDialog.svelte`, `AuthPane.svelte`, `CodePanel.svelte`, `tabs.svelte.ts` | New |

### 3.12 Visual system

- Strata tokens only (`--st-*`, `--vc-*`), on the Client's tide space (D591).
- Light and dark themes, with the dark cards on the slate (D601). Capsule controls, the segmented control for sub-tabs (D660), concentric radii (D610, D757), and method tags in `--vc-m-*`.
- `pnpm audit:style` (GATE-STYLE) must pass at 1440 and 1024 in both themes.
- The mockup uses exactly these tokens (copied, not linked, so it stands alone).

---

## 4. Decision rows (Round 171)

The rows as logged. D1704–D1730, D1751–D1760 and D1776–D1800 were added during the build; see the decision log for them.

| # | Topic | Decision | Supersedes |
| --- | --- | --- | --- |
| D1681 | Scratch Pad | When no project is open the engine is rooted at the Scratch Pad: `<data>/scratchpad`, a vc-managed folder laid out like a project. Its config holds environments (profiles), vars and auth, its api files are saved requests (a file is a collection), and its `.vibranium/history.db` is its history. vc seeds `vibranium.config.yaml` once (`create_new`) with profile `local`. The UI never calls it a project | — |
| D1682 | User data folder | `<data>` is Tauri's `app_data_dir()` for `io.github.v007m.vibranium` on every OS: macOS `~/Library/Application Support/…`, Linux `$XDG_DATA_HOME/…` (else `~/.local/share/…`), Windows `%APPDATA%\…`. It is created `0700`. `vc ui` and the desktop share it. The user config stays at D129's path | — |
| D1683 | `GetProject.scratchpad` | `GetProjectResponse` gains `scratchpad` (7), `shell` (8: browser or desktop, set by the launcher) and `recent` (9: name and `~` path, desktop only). Views other than the Client, Your settings, Appearance and Help treat `scratchpad` like `configured: false` | extends D716, D760 |
| D1684 | Desktop opens without a folder | `vc-desktop` never shows a picker at start. It opens a folder given to it, else the last place (Scratch Pad or folder) if it still exists, else the Scratch Pad. `DesktopError::NoFolder` goes. `state.json` keeps `last`. File › Scratch Pad sits above Open Project…, and the Scratch Pad is pinned first in Open Recent and the tray | D1594 (start), D1595 (state fields), D1598 (File menu) |
| D1685 | `vc ui` outside a project | With no project found and no `--project`, `vc ui` serves the Scratch Pad and says so on stderr. `--project <dir>` on a folder with no config keeps D716's Get started | D716 (the implicit case) |
| D1686 | Needs a project | In the Scratch Pad, Tests, Runs, Agents and Settings › Project show "Tests need a project", with Open/New project (desktop) or the commands (`vc ui`). An unconfigured folder keeps D731's Get started | D759 (where it shows) |
| D1687 | Shell requests | `RequestShell{action, recent?, then_view?}` (open project, new project, open Scratch Pad, open recent n) is forwarded one way to a launcher channel (`EngineApi::shell_requests`, `try_send`). With no channel it is `unimplemented`. The page never sends a path; `then_view` passes D1602's view registry; the shell shows native UI before acting | D1597 (in part: a server-relayed request, never IPC) |
| D1688 | Scratch Pad secrets | Secrets typed in the Scratch Pad are stored in the OS keychain (service `io.github.v007m.vibranium.scratchpad`) by a new `keychain` secrets provider. YAML holds `${secret.NAME}` only. `SetSecret{name, value}` is write-only and refused outside the Scratch Pad. D247 holds for projects | — |
| D1689 | No cookie jar | The Client keeps no cookie jar in v1. The Cookies tab parses `Set-Cookie`; sending cookies is explicit (header, var or `apply.cookies`). A jar would be per environment, behind a `CookieJar` port | — |
| D1690 | Save to project | `vibranium` importer (api YAML → drafts; also `vc import vibranium <file>`). `scratchpad:<fileId>` (or `scratchpad:`) is resolved by the engine against the Scratch Pad by file ID, read-only. The Import wizard's source list gains Scratch Pad. In the Scratch Pad, Save to project… asks the shell to open a project with `then_view=/client?import=scratchpad&only=…`. Removing the originals is a separate, later step | — |
| D1691 | Open tabs persist | Client tabs persist per workspace in `localStorage` (`vc.client.tabs:<workspace>`): api IDs, and scratch tabs' method, URL, query, header names and safe values, body and title. Credential-like header values are dropped | D539 ("tabs live for the page") |
| D1692 | Client v3 layout | The Client is a REST-client layout: sidebar (workspace switcher, Collections, History); tabs; request bar (method/type, URL, Send ▾, Save ▾, `</>`); request sub-tabs Params, Headers, Body, Auth, Vars (when used) and Checks; response Body (Pretty/Raw/Preview), Headers, Cookies, Timeline, Checks (when used). Side by side above 1100 px of card width | ui.md §4 layout, D563 (bar contents) |
| D1693 | Flows leave the Client | The flow-test list and editor move to Tests › Flows (`/tests/flows`), reusing `FlowPanel` (Sarath: "focussing on the api related elements more than test") | D251 (placement only) |
| D1694 | Checks, not Tests | The api's `expect` sub-tab is called **Checks**, last and optional, so it is not confused with the Tests space or "Save as test" | ui.md §4 "Expect" |
| D1695 | Folded tabs | The request Options tab goes (Send and keep is in the Send menu). Response Timing and Output merge into Timeline, and Checks and Saved merge into Checks | ui.md §4 tab lists |
| D1696 | Method and type in one select | One select holds the HTTP methods, then GraphQL, SSE and WebSocket (gRPC and JSON-RPC greyed) | D563 (separate type select) |
| D1697 | Save | ⌘S saves: an api tab writes its pointer edits directly through the guarded `EditFile` with a toast (Review changes… keeps the diff); a scratch tab opens Save request (name, collection), merged through the HAR import (D760) | — |
| D1698 | Auth sub-tab | Inherit, None, every auth definition by name, then New auth…, which writes a definition into the Scratch Pad config (in a project it opens Settings › Auth). `AdhocCall.auth` stays a name | ui.md §4 Auth tab (read-only today) |
| D1699 | Environment picker | The env pill opens a popover: search, profiles (active ✓, default, LIVE · PROD), active vars, layers, Globals (user config `vars`), Manage environments… (a vars × environments grid written by guarded `EditFile`) and Explain merged config. ⌘E opens it | D504 (now built) |
| D1700 | Code panel | A `</>` panel shows cURL, `vc call` and YAML for api and scratch tabs. `ExplainApiRequest` gains `adhoc` (6). Credentials are placeholders unless "Include credentials" is on, which resets after each copy | `CurlDialog` |
| D1701 | Chords in a browser | The desktop takes ⌘T, ⌘W, ⇧⌘T and ⌃Tab. In a browser, where Chrome reserves them, the page uses ⌥T, ⌥W, ⇧⌥T and ⌥]/⌥[. ⌘S, ⌘L and ⌘E work in both; ⌥1–⌥9 pick tabs. `GetProject.shell` picks the set, and tooltips and Help show the one in force | D493 (refined) |
| D1702 | History re-open | Re-opening a history row restores method, URL, query, headers and body from the masked exchange. Masked values come back empty and are flagged "re-enter" | D565 (method and URL only) |
| D1703 | Paste cURL | Pasting a cURL command into the URL field fills the tab through the `curl` importer's preview, with no write | — |

---

## 5. PR plan (in order, ~400 changed lines each, tests first)

Each PR writes its acceptance tests first, passes `mise run gates` (including GATE-STYLE for web PRs), updates the docs it touches, and adds a help entry and a changelog line where users see it.

| # | Scope | Tests first | Main changes |
| --- | --- | --- | --- |
| 0 | Docs | — | This note, Round 171, and the LLD engine-API rows (`GetProject`, `RequestShell`, `SetSecret`, `Import` `vibranium`) as each lands |
| 1 | `vc-adapter-system`, `vc-engine` | `UserData::default_path` per OS (`MemoryEnvironment`); `ensure` makes `0700` and seeds once, never overwriting an edited config; `EngineBuilder::scratchpad()` builds; an ad hoc call there records history in `<scratch>/.vibranium`; `Init` and `Demo` refused; `ProjectInfo.scratchpad` | `user_data.rs`, `scratchpad.rs`, builder constructor, `Place` on `Engine` |
| 2 | proto, `vc-server` | `GetProject` fields; `RequestShell` forwards to the channel, is `unimplemented` without one and rejects bad indices and views; `ExplainApi` with `adhoc` gives curl | additive proto, `project_rpcs`, `shell_rpcs.rs`, `explain_api` adhoc branch; regenerated TS/Python |
| 3 | `vc-cli` | `locate_or_start` picks the Scratch Pad with no project and no `--project`, and D716 with `--project`; stderr line | `project.rs`, `ui.rs` docs, `cli-workflow.md` |
| 4 | `vc-adapter-secrets`, engine, server | `KeychainSecrets` over `FakeKeychain`: get, missing, error; `SetSecret` refused outside the Scratch Pad; value never echoed | provider + registry entry, `set_secret`, RPC |
| 5 | `vc-adapter-importers`, engine | `vibranium` importer round-trip (method, path, query, headers, body, auth name, vars, expect); literal secret lifted; `scratchpad:` by file ID only (rejects `/`, `..`, unknown ID) | importer, `scratchpad:` resolution in `import.rs` |
| 6 | web shell | `needsProject(path, status)`; `NeedsProject` variants (desktop buttons via `RequestShell`, commands for `vc ui`); status line shows Scratch Pad | `project.svelte.ts`, `NeedsProject.svelte`, layout |
| 7 | web Client 1 | Sidebar (workspace switcher, Collections, History, no Flows); `/tests/flows` hosts the flow editor; tab persistence and dirty dot; component tests ported from `ClientSidebar`/`FlowPanel` | `ClientSidebar`, `ClientScreen`, `tabs.svelte.ts`, Tests route |
| 8 | web Client 2 | Request bar (merged select, Save ▾, ⌘S/⌘L/⌘T/⌥T/⌘W/⌥W/⌘E), paste-cURL | `RequestBar`, `keys.ts` |
| 9 | web Client 3 | `RequestPane` with Params, Headers (inherited, lock), Body modes, Auth, Vars, Checks for both tab kinds; Save request dialog | `RequestPane`, `AuthPane`, `SaveRequestDialog`, `scratch.svelte.ts` |
| 10 | web Client 4 | Response tabs (Pretty/Raw/Preview, Headers, Cookies, Timeline, Checks); `CodePanel`; full history re-open | `ResponsePanel`, `CodePanel`, `HistoryList` |
| 11 | web env | `EnvPicker` popover, `EnvManager` grid writing guarded pointer edits, Globals link, New auth… in the Scratch Pad | `TopBar`, new components, `configEdits` reuse |
| 12 | `vc-desktop` (on `s/desktop`, built by the desktop lane) | lifecycle: start without a picker, `Place::Scratchpad`, `last` in `state.json`, recent pinned; handles `ShellRequest` and `then_view` navigation | folds into desktop PR 7/8; done (D1747–D1749) |
| 13 | e2e, docs site, help | Playwright: open with no project → send → save to Scratch Pad → switch env → save to project; style audit both themes; help pages (D764) and changelog | `web/tests/client.spec.ts`, `web/tests/client-v3.spec.ts` (D1727), `site/` |

PRs 1–5 are independent of 6–11 once PR 2's proto lands, so two lanes can run, one for engine and server and one for web, without sharing files.

---

## 6. Sarath's answers (24 December 2026)

1. **Scratch Pad: yes to both.** A vc-managed folder laid out like a project, and `vc ui` outside a project opens it. `--project <dir>` keeps the setup flow (D1681, D1685).
2. **Secrets: the OS keychain**, clearly namespaced and easy to find, replace and clean (D1688, D1704):
   - Every entry uses one keychain service, `io.github.v007m.vibranium.scratchpad`, and the account is the secret name. Entries are found by the service; there is no custom label (D1708).
   - The Scratch Pad settings list every stored secret by name, never by value. Each one can be replaced or deleted, and there is "Remove all Scratch Pad secrets".
   - As built (D1723): a Scratch Pad secrets section on Settings › Your settings, shown only in the Scratch Pad.
   - The same is available on the CLI as `vc secrets list|set|remove --scratchpad`.
   - The files hold only `${secret.NAME}`.
3. **Desktop: reopen the last project or Scratch Pad,** and open the Scratch Pad on first launch or when the last one is gone. The narrow one-way shell RPC is allowed, and it partly overrides D1597 (D1684, D1687).
4. **Labels:** the request sub-tab is **Checks**, and Flows move to Tests › Flows (D1693, D1694).

### 6.1 Keychain names and labels (D1704)

`keyring-core`, the keychain dependency vc already has, cannot enumerate entries on every platform (search is macOS-only, and feature-gated on Windows) and cannot set a macOS item's label. So:

- **Names are declared.** The names are those the Scratch Pad's `.env.schema` declares, which `${secret.NAME}` needs anyway (V2106). `set` declares the name, then stores the value, so a name that cannot be declared leaves no value behind and a value the keychain refuses leaves the name listed as missing (D1788); `remove` deletes the value, then the declaration unless a Scratch Pad file still reads `${secret.NAME}`, read from its strings, or from its text when it does not parse (D1760, so a broken file neither blocks a removal nor loses a name it reads; the guard then checks the edit, and a refusal says the value is gone and why the name stays). Every name is checked before the first value is deleted, so a bad one deletes nothing, and an error after a value is gone names the values already removed (D1789); an `export NAME=` declaration goes as `NAME=` does (D1790). "Remove all" does that for every declared name. The list says whether the keychain holds each value. In the Scratch Pad the provider is always `keychain`.
- **Labels.** Sarath chose "service name is enough" (D1708). Every entry is found by the service `io.github.v007m.vibranium.scratchpad`, with the secret name as its account; macOS shows the service as the label, so searching "vibranium" in Keychain Access lists them all. There is no custom label and no `security-framework` dependency.

### 6.2 The shell RPC contract (for the desktop lane)

`RequestShell` is in `proto/vibranium/engine/v1/engine.proto` and the LLD's engine-API table. The server forwards each request to the launcher's channel (`EngineApi::shell_requests(mpsc::Sender<ShellRequest>)`, `try_send`); a full channel is `resource_exhausted`, and without a channel the RPC is `unimplemented`. `recent` is an index into `GetProject.recent`, checked against its length; `then_view` must pass the same view registry deep links use. The desktop lane wires the receiving end on `s/desktop` (§5, PR 12).
