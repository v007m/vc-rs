# The desktop app: `vc-desktop` on Tauri 2 (#98)

Status: approved by Sarath on 22 December 2026 (Round 164, D1590–D1619), with every recommendation of the design draft; the lifecycle, deep links, tray and release job and the smoke e2e were refined in Round 172 (D1731–D1745). It supersedes D744's deferral. macOS comes first: a signed and notarised dmg for arm64 and x64. Windows and Linux builds follow later.

## Goal and scope

Ship the web UI as a desktop app. It is one `vc-desktop` binary that runs the engine and `vc-server` in its own process, and a native window that shows the same page `vc ui` serves. The page does not change: it talks to the engine over the same guarded loopback Connect transport (D745), and it never calls the shell.

The desktop adds what a browser tab cannot:

- the Scratch Pad when no project is open, a native folder picker and a list of recent projects;
- native menus that mirror the palette;
- a notification when a run ends;
- a tray icon that keeps schedules firing while the window is closed;
- `vibranium://` deep links;
- the environment of the login shell, for an app started from the Dock or Finder.

Out of scope for v1:

- an auto-updater (D1604);
- a Homebrew cask;
- `vc-demo` served inside the app (onboarding's "Try the demo" still shows the command);
- Windows and Linux signing.

## Process model (D1591)

The app is embedded, not a sidecar. Tauri's main thread runs the event loop. One tokio multi-thread runtime, shared with Tauri through `tauri::async_runtime::set`, runs:

- the engine (`EngineBuilder::for_project`, or the folder it started in, as in D716);
- `EngineApi` as a scheduled service;
- `vc-mcp` over HTTP;
- `vc-server`, bound to `127.0.0.1`.

The window is a Tauri `WebviewWindow` on `WebviewUrl::External(launch_url)`. The page trades the launch token for the cookie once. From then on it is exactly the `vc ui` page.

A sidecar `vc ui --no-open --port 0` was rejected:

1. D745 says the engine runs in process.
2. A graceful stop on quit needs an interrupt that runs cleanups. In process, that is `Server::serve`'s shutdown future: streams stop, runs are interrupted and their cleanups run, with a 5 s grace. A Windows sidecar cannot be sent a Ctrl-C without console tricks.
3. With one binary there is nothing to sign twice, no version skew, no orphaned child after a crash and no token passed over a pipe.
4. A sidecar needs Tauri's `shell` plugin and process spawning, which the lockdown forbids.

The cost is that the desktop links the engine, so it is the size of `vc` plus Tauri, and an engine crash takes the window with it. The engine forbids panics, so that risk is acceptable.

Startup order in `main`:

1. `vc_engine::launch_plugin(std::env::args_os())` comes first. When `vc-desktop` is started as the Linux plugin launcher, it acts as one and never reaches Tauri (D1606). Then `login_env::probe`: started as `vc-desktop --vc-login-shell`, it leads a session of its own and becomes the login shell (D1827).
2. Build the runtime.
3. Read the state file and pick the first place, with no folder picker (D1684, D1747): the first argument that is a folder (its schedules run even inside a held project, as the person started the app there, and the first bind takes the root served off `held`, D1839), else the last place (`last` in `state.json`, the Scratch Pad or a folder that still exists), else the Scratch Pad, `<app data dir>/scratchpad`, made when missing. A place that cannot be served gives a notice and the Scratch Pad instead; when the Scratch Pad cannot be served either, a native error dialog shows before the app exits (D1822). Later, a place that cannot be served gives a notice and the one before it is served again with its schedules (the same project, held again, when only its schedules were released), else the Scratch Pad; the app exits only when that fails too (D1829).
4. Build the engine (`EngineBuilder::scratchpad_at(<app data dir>)` for the Scratch Pad) with `plugin_launcher(current_exe)` and the login environment (D1605). The login shell (`$SHELL -i -l -c`, 3 s limit, then killed) is asked while the runtime and the app start. Its variables are printed with `env -0` between a start and an end mark, so whatever the startup files print is skipped; the read stops at the end mark, and on Unix the shell's own process group is then killed, so a program a startup file left running cannot hold it up (D1824). The shell runs in a session of its own, with no terminal: the app starts itself as the probe (`vc-desktop --vc-login-shell`), which calls `setsid` and becomes the shell (D1827). `_`, `PWD`, `OLDPWD` and `SHLVL` are left out. A shell that fails or is late gives none (D1617).
5. Bind, with the project's schedules held when `state.json` holds it (D1819), with the channel `RequestShell` sends the page's requests to and the recent projects `GetProject` lists (D1748).
6. Open the window, put up the tray and listen for links and the page's requests.
7. Hand the server to the shell task and run the event loop.

The lifecycle (`lifecycle.rs`) is a pure state machine, `transition(state, input) -> (state, commands)`, as the project rules require (D1731):

- **Phases:** `Starting` (binding), `Serving`, `Asking(after)` (a question is up; a yes goes on to open, switch or quit), `Switching(request)` (stopping, then binding the request's place: the Scratch Pad or a folder) and `Quitting`.
- **Inputs:** open (a place, with where it came from: chosen, a link, or a link the person confirmed), open recent n (with a view the page asked for), bound (the Scratch Pad or the root, and the bind number), unbound, page loaded, run started or ended (with the bind number), close requested (with whether a schedule fires), quit requested, answered, stopped, show, check for updates.
- **Commands:** bind (with the place's schedules run or held, as its grant says for the root opened, D1813, D1836), load the launch URL, navigate to a view, ask, show, hide, remember the recent list, save the held projects (D1819), show the run count, stop the server, check for updates, exit.

One shell task (`shell.rs`) owns the server, the state file and the menus. The window, the menus, the tray and the plugins only send inputs over one channel; the shell feeds each to the machine and carries out the commands, so nothing is shared and nothing is locked. A request that comes while the app asks, binds or stops waits, and the newest wins. Before it shows a view or stops the server, the shell asks the page whether it holds unsaved edits; with some, it asks "Discard unsaved changes?", and Keep Editing calls the navigation, switch or quit off (D1823). A view for the open project waits while its launch page loads, so the token exchange is never cut off (D1814). A quit while a question is up is carried out once it is answered (D1815). A folder that cannot be served shows a notice, and the project before it is served again. The machine is unit-tested without a webview.

## Window features

### Projects (D1594, D1595)

- File › Open Project… (⌘O) shows a native folder picker (`rfd`, not `tauri-plugin-dialog`, which pulls in `tauri-plugin-fs`).
- New Project… is a folder pick, after which onboarding's Init runs (D716).
- File › Open Recent lists the Scratch Pad first, then up to 10 projects, newest first, as "name — parent folder", or a disabled "No Recent Projects". The Scratch Pad is never one of the 10. Missing folders are pruned when the app starts (D1749).
- File › Scratch Pad, above Open Project…, opens the Scratch Pad as a switch does (D1684, D1749).
- The page's buttons (Open project, New project, Scratch Pad, a recent project) reach the shell through `RequestShell` (D1687): the server checks each request and `try_send`s it on a channel of 4; `requests.rs` turns Open and New into the same folder pickers as the menu, and the Scratch Pad and a recent project (an index into `GetProject.recent`, which lists Open Recent's projects in its order, with `~` for the home folder) into the lifecycle's inputs. A `then_view` the server allowed opens once the place has loaded (D1748).
- One window and one engine per running app. Open Project, a deep link, a macOS file-open and a second launch all go to the running instance (`tauri-plugin-single-instance`). A second launch's first folder argument, read against its working folder and taken as its real path in the plain form (D1839), so it compares with the folder served, opens; with none, the window comes to the front (D1738).
- Switching projects asks first when runs are in flight ("Stop 2 runs?"; their cleanups run). It then stops the server gracefully, builds a new engine and binds again, with new secrets, on the same port, or a free one if that is taken. The shell sends the bound port to the window's navigation lock over a `watch` channel before it loads the new launch URL. The window is never made again: destroying the only window reads as a quit to the event loop. A view the request names opens once the new launch page has loaded: the launch token is used once, and its 303 goes to `/` (D1735).
- `<app data dir>/state.json` keeps the recent projects, the last place (`"last": "scratchpad"` or a folder's path, D1747; a root served held without being remembered never becomes it, so `last` stays the place before, D1838), the last port, the window frame and `held`, the recent projects a link opened whose schedules are held (D1819). Folders are kept in one plain form: Windows' verbatim `\\?\` drive prefix comes off where the short form means the same (D1820). One task owns it, because locks are banned. It is not part of the user config. A file that does not parse gives the defaults, and so does each field of the wrong shape on its own: a relative path, port 0 or past 65535, a frame with no size, a `last` that is neither (D1618). At start the app loads it, prunes the folders that are gone (a gone `last` too), puts the project's root first, binds the last port if it is still free (else any free port) and saves it back through a temporary file and a rename.

### Menus (D1597, D1598)

- **App:** About, Settings… (⌘,), Quit Vibranium (⌘Q, the shell's own item, so a quit with runs in flight can ask, D1733).
- **File:** Scratch Pad, Open Project… (⌘O), New Project… (a folder picker that can make a folder), Open Recent, Close Window (⇧⌘W, because ⌘W is the page's tab close, D493).
- **Edit:** the standard roles, which WKWebView needs for copy and paste.
- **View:** the four spaces of the rail (⌘1–⌘4, the page's own keys) and Command Palette (⌘K); Settings is App › Settings… (⌘,) (D1619). Reload (debug builds only).
- **Window**, and **Help** (Documentation, Report an Issue, Check for Updates…).
- The page's own chords (⌘T, ⌘W, ⌘↵) are never menu accelerators.

The shell's own items map from menu ID to an action through one table that the menu bar and the tray share; the menu bar is made again when the recent list changes (D1739). A menu item that acts on the page is sent one way: the shell runs a fixed `window.dispatchEvent(new CustomEvent('vc:command', {detail: '<id>'}))` through the webview's native eval, which page CSP does not govern. The IDs come from the palette registry (`web/src/lib/shell/commands.ts`). The page ignores IDs it does not know, and it still has no way to call the shell.

### File watching (D1601)

Watching belongs to the server, so `vc ui` gets it too. `EngineService.WatchFiles` is a server stream over `Engine::watch()` (the `FileWatcher` port, notify per D190, 200 ms debounce). It streams batches of changed definition paths. The web UI refreshes the tree and the diagnostics, and an open editor whose file changed shows the existing Reload / Keep mine choice (D475). There is no desktop-only watcher.

A page follows the stream only while it is shown: a hidden tab closes it, and on its return opens it again and reads the files again, the open editor's file included. A server keeps at most four watches open; one more is refused with `resource_exhausted`, and that tab watches nothing until it is next shown (D1818).

### Run notices and notifications (D1600)

`EngineApi::run_notices(mpsc::UnboundedSender<RunNotice>)` is the seam. The server sends `Started` and `Ended { kind, outcome, run, duration, label }` for every `Run`, `RunLoad` and scheduled run. The channel is unbounded, so a send never holds a run back and no notice is dropped (D1812). `kind` is run, load or scheduled; `label` is the selector, the scenario or the schedule ID.

The desktop posts a native notification through `tauri-plugin-notification`, from Rust only:

- when a person's run ends while the window is not focused;
- always, for a scheduled run.

The text is the outcome, the duration and the label, never a value: "Run failed" over "users.crud · 4.2 s", with "All tests" for an empty selection. The same channel feeds the "runs in progress" count that quit, switch and the tray use; the shell says a server is bound before it posts that server's notices, so the first run is counted (D1812). Runs an agent starts over `/mcp` do not pass through `EngineApi`, so they are not counted.

### Deep links (D1602)

The scheme is `vibranium://`, since `vc` is short enough to collide with another app.

- `vibranium://open?project=<absolute path>`, optionally with `&view=` one of `/runs/<id>`, `/tests/<fileId>` or `/client`.
- A deep link only navigates. It never runs, writes or sends anything.
- A project not in the recent list, and not inside one of its projects (D1831), asks first, showing its whole path, and the disk is not looked at before the person says yes (D1816). Once opened, its schedules wait until the person opens it from the app themselves, which the dialog says (D1813); the hold is remembered, so a later link or the next start keeps it (D1819). A link's path is compared with the recent projects in the plain form, by its text alone; one that reaches a folder through a link (macOS `/tmp`) asks first (D1820). What a link binds is settled from the root the engine opened, before the scheduler starts (`Grant`, D1836): a link vouches for the recent projects, a confirmed one for the folder said yes to, and any other root (a project nested in a known one, such as a vendored repo, a submodule or `node_modules/x`, a link's target, or a folder above) is served with its schedules held and is neither remembered nor held, until the person opens it themselves. So a link into the open project is bound like any other rather than only showing its view.
- The parser (`deep_link.rs`) is strict (D1736): host `open`, path empty or `/`, no user, port or fragment, at most 2048 bytes, and only the keys `project` and `view`, each once. The project is absolute with no `..`, no prefix but a drive letter, and no control, line separator or bidi formatting character; a network share or device path (`\\host\share`, `//host/share`, `\\?\`, `\\.\`, `/net/…`, however it is written, and `/Net` on macOS, D1833) and a `file:` URL with a host are refused as not on this computer (D1817). It is made canonical, and must be a folder, only when it is served. The views are a registry: `/runs/<n>` follows the page route's integer rule, `/tests/<fileId>` takes dotted words of letters, digits, `-` and `_` (at most 200), and `/client` takes nothing after it.
- Anything else is dropped with a notice, "Link not opened", that gives the reason and never the link.
- `/tests/<fileId>` opens the editor on the file `Engine::list` gives for that ID (`/tests/editor?file=<path>`), or the Tests space when the project has errors or no such file (D1737). No view URL carries the launch token.
- A folder dropped on the Dock icon arrives as a `file:` URL and opens as if chosen. Its path is checked as a link's project is (no `..`, no network share, no character a dialog would not show; D1840). Only the system's open of a file sends one, since the app registers no `file:` handler, so it stays the person's own act. `tauri.macos.conf.json` declares the app a viewer of `public.folder` (rank Alternate), so Finder lets a folder drop on it.

### Tray and close (D1603)

- The tray menu: Show Vibranium, Open Recent (the Scratch Pad first), "N runs in progress" (a disabled label), Quit Vibranium (D1739).
- Closing the window hides it to the tray while this server runs a schedule that fires (`Serving::fires`: it has a scheduler, so its schedules are not held, D1828) or runs are in flight, so D520's schedules keep firing. Otherwise the app quits on Windows and Linux. On macOS it always hides and stays in the Dock; the Dock icon shows it again (D1734).
- Quit with runs in flight asks, then stops gracefully: the server's runs and the scheduled runs are interrupted, and their cleanups waited for (scheduled runs at most 10 s, D1811). A quit the system asks for is held and goes the same way (D1733). Every run notice is counted with its server's bind number, so a stopped server's late notices do not count (D1732).
- On Linux the tray needs libayatana-appindicator. Without it there is no tray. Dialogs are GTK's own (rfd's `gtk3`), never the portal's zenity fallback (D1835).
- On Windows the programs the app starts open no console window (`CREATE_NO_WINDOW`, D1834); each plugin's stderr goes to its log.

### Title bar (D1599)

A custom drag region needs `data-tauri-drag-region`, which works through IPC, and the page has none. So the native title bar stays, transparent with a hidden title on macOS. This supersedes D513's traffic lights in the rail, for the desktop only. The web UI draws no traffic lights, so it does not change.

### Updates (D1604)

No auto-updater in v1. It would need an updater keypair, a hosted `latest.json` and signed builds, and it would check in the background, against D1021. Help › Check for Updates… asks GitHub on demand through `Engine::newer_release`, as `vc version --check` does. A newer release offers "Open the Release Page" (`/releases/tag/v<version>`) or Later; otherwise the dialog says the app is up to date, or why GitHub could not tell (D1740).

## Security (D1593, D1596)

1. **Loopback only.** `ServerBuilder` binds `127.0.0.1`, and the desktop has no host option. The webview uses the `127.0.0.1` literal, never `localhost`.
2. **Port.** The token is the secret, the port is not. The first launch takes a free port. Later launches reuse the last port (from `state.json`) and fall back to a free one when it is taken. A stable port keeps the page's origin, so D528's `localStorage` prefs survive restarts. A squatter on the old port only causes the fallback, because the webview only navigates to a port the app bound itself.
3. **Token.** Every bind (each launch and each project switch) makes new launch, session and agent secrets. The launch URL never leaves the process: it is not printed or logged, and the navigation handler never logs a full URL. The server's 303 removes it from history. The cookie stays HttpOnly and SameSite=Strict.
4. **CSP.** The server's header does not change (D311). `app.security.csp` in `tauri.conf.json` is the same strict policy, for any asset Tauri itself would serve. There are none, because no `frontendDist` is embedded.
5. **No IPC.** No capability files, `withGlobalTauri: false` and no `invoke_handler`. The page's origin is remote to Tauri, so its ACL refuses every IPC call, plugin calls included, even though `__TAURI_INTERNALS__` is injected. The plugins (notification, deep-link, single-instance, opener) are used from Rust only. There is no `shell`, `fs`, `http`, `updater` or `dialog` plugin. The desktop's own writes go only to `state.json`.
6. **No remote content.** `on_navigation` allows only `http://127.0.0.1:<bound port>/…`. An `https:` link is cancelled and opened in the system browser from Rust (`tauri-plugin-opener`). A view asked for before a question never shows after it (D1832). The page's frames may also be exactly `about:srcdoc` (the HTML preview) and `about:blank` (D1825). Every other scheme is refused, and so are new windows and downloads. Devtools are only in debug builds.
7. **GUI environment (D1605).** An app started from the Dock gets launchd's minimal `PATH` and none of the user's shell variables, so `${secret.X}` from the env provider (D163) would be empty and `git`, `node` and `npm` would not be found. On macOS and Linux the desktop reads the login shell's environment once at start (`$SHELL -l -i -c 'env -0'`, 3 s limit, as VS Code does). It hands that to the engine through `EngineBuilder::login_environment`, laid over the process environment for `${env.*}`, env secrets and every program the engine starts, plugins included: a plugin gets the login shell's `PASSED_ENV` values and its bare `entry.command` is found on the login `PATH` (D1826). `std::env::set_var` is not an option: it is unsafe in edition 2024, and `unsafe_code` is forbidden.
8. **Keychain on macOS.** The cache key `vc` keeps in the keychain is read by a binary with a different code signature, so the first read asks once (Always Allow). Unsigned builds ask again after every rebuild.

## Crate and layering (D1592)

- `crates/apps/desktop`, package and binary `vc-desktop`, `publish = false`, `[package.metadata.dist] dist = false`, `[lints] workspace = true`.
- `build.rs` runs `tauri-build`. `tauri.conf.json` and `icons/` sit beside it.
- Modules, each at most 400 lines: `main.rs` (thin), `shell.rs` (the task that carries out the commands), `lifecycle.rs` (the pure state machine), `state.rs` (the state file and the recent list), `serve.rs` (the engine and the server), `window.rs` (the app, the window and its lock), `navigation.rs` (pure: allow, open outside or refuse), `deep_link.rs` (a pure parser), `links.rs` (links, file-opens and second launches as inputs), `menu.rs` (the menus and their action table), `tray.rs`, `notify.rs` (a `RunNotice` as text, and its count), `prompts.rs` (the dialogs' text), `paths.rs` (folders in one form), `unsaved.rs` (asking the page for unsaved edits), `login_env.rs` and `error.rs` (a `thiserror` `DesktopError`; no `anyhow`).
- No `static`, no `Mutex` or `RwLock` (state lives in owner tasks reached through channels), at most 3 parameters, and no string `match` of 3 or more arms: menu IDs and deep-link views are registry tables.
- Layer L7, beside `vc-cli`. It may depend on `vc-engine`, `vc-server` and `vc-mcp`. No crate depends on it, and it never depends on `vc-cli` or `vc-tui`. Its arch-tests row (D1615):

  ```rust
  ("vc-desktop", &["vc-engine", "vc-server", "vc-mcp"]),
  ```

- The `vc ui` assembly (EngineApi, the MCP service, `EmbeddedUi`, bind) moves into a `vc-server` helper that both launchers call, so it is not duplicated. MCP is already generic (`ServerBuilder::mcp<S>`), so `vc-server` gains no edge.
- `vc-desktop` turns on `vc-server/ui` and `vc-mcp/http`, so a `--workspace` build compiles them for every member. `vc-cli`'s G12 refusal is unaffected, because it hangs on `vc-cli`'s own `web-ui` feature.

## Dependencies (D1590)

- `tauri` 2 (feature `tray-icon`; no `devtools` in release builds), `tauri-build`, `tauri-plugin-notification`, `tauri-plugin-deep-link`, `tauri-plugin-single-instance` (feature `deep-link`), `tauri-plugin-opener` and `rfd`.
- No JS package: `@tauri-apps/api` and `@tauri-apps/cli` are not used. `tauri-cli` is a mise tool, outside `Cargo.lock`.
- `serde_json` is a dependency too: `tauri::generate_context!` expands to code that names it. cargo-machete cannot see that, so the crate lists it under `[package.metadata.cargo-machete] ignored` (D1614).
- `cargo deny` has these entries, which Sarath approved (D1614, D1615). `[bans] skip`, each a second version that Tauri's tree (or rfd's) brings beside the workspace's:
  - `base64@0.21` (swift-rs, Tauri's macOS build helper), `hashbrown@0.12` and `indexmap@1` (schemars 0.8), `schemars@0.8`, `schemars_derive@0.8` and `serde_derive_internals@0.29` (tauri-utils and tauri-plugin; rmcp is on schemars 1);
  - `libloading@0.8` (rfd via wayland-sys and dlib), `quick-xml@0.41` (rfd via wayland-scanner), `system-deps@7` (soup3-sys), `miniz_oxide@0.8` (png, the icons);
  - `zbus@5` and `zbus_macros@5` (the notification, opener and single-instance plugins on Linux; notify-rust is on zbus 6), `windows-sys@0.101` and `windows-link@0.101` (zbus 6, async-io and polling).
- `[advisories] ignore`: RUSTSEC-2026-0370 (`zvariant` 5), RUSTSEC-2026-0371 (`zbus_names` 4) and RUSTSEC-2026-0372 (`zvariant_derive` 5), unmaintained since zbus 6 took them in, and reached only through zbus 5 on Linux; and RUSTSEC-2026-0724 (`zbus` 5 stops reading at an unknown header field; only zbus 6.9 has the fix, D1746). They all go when the plugins move to zbus 6.
- `openssl-sys` stays banned: there is no updater and no native-tls.

## Packaging and signing

### macOS first (D1607, D1612)

- `mise run desktop:mac` (`scripts/desktop-bundle-mac.sh`) builds the web UI, then the `.app` with `cargo tauri build --bundles app` (tauri-cli is pinned in `mise.toml`), then the `.dmg` with `hdiutil`: the app beside a link to `/Applications`, in `target/release/bundle/dmg/Vibranium_<version>_<arch>.dmg`. Product "Vibranium", bundle id `io.github.v007m.vibranium`.
- Tauri's own dmg step is not used (D1616): it lays the window out by driving Finder through AppleScript, which a headless or CI session cannot do, and it would pack the app before the app is signed. With `--profile <notary profile>` the script signs, notarises and staples the app first, makes the image from that app, then signs, notarises and staples the image.
- A `.app` in a `.dmg`, for arm64 and x64. macOS 12 or later. A local build is for the host's architecture unless `--target <triple>` names another (`x86_64-apple-darwin` on Apple silicon, after `rustup target add`); the bundle then lands under `target/<triple>/release/bundle` (D1883).
- Hardened runtime, no App Sandbox: the engine needs arbitrary project, file and process access.
- `scripts/desktop-sign-mac.sh` signs, notarises and staples a built bundle. It finds a "Developer ID Application" identity with `security find-identity`, signs with `codesign --options runtime --timestamp`, submits with `xcrun notarytool submit --keychain-profile <profile> --wait`, staples with `xcrun stapler staple` and checks with `spctl -a -vv`. It reads no secret from a file: the certificate is in the login keychain and the notary credentials are a keychain profile. With no Developer ID identity it stops and says what to create.

### What Sarath does, once

The Apple Development and Apple Distribution certificates on this Mac are for the App Store. An app shipped outside the Mac App Store needs a **Developer ID Application** certificate, which only the team's Account Holder can create.

1. **Create the certificate.** Xcode › Settings… › Accounts, select the team, Manage Certificates…, then **+** › Developer ID Application. Xcode puts the certificate and its private key in the login keychain. Check it with:

   ```sh
   security find-identity -v -p codesigning | grep "Developer ID Application"
   ```

2. **Make an App Store Connect API key for notarisation.** App Store Connect › Users and Access › Integrations › App Store Connect API › Team Keys, **+**, access "Developer". Download `AuthKey_<KEYID>.p8` (it downloads once) and note the Key ID and the Issuer ID.

3. **Store the notary credentials in the keychain.**

   ```sh
   xcrun notarytool store-credentials vibranium-notary \
     --key ~/Downloads/AuthKey_<KEYID>.p8 --key-id <KEYID> --issuer <ISSUER-UUID>
   xcrun notarytool history --keychain-profile vibranium-notary   # checks the profile
   ```

   Then move the `.p8` somewhere safe, outside the repository.

4. **Build and sign locally.**

   ```sh
   mise run desktop:mac -- --profile vibranium-notary
   spctl -a -vv target/release/bundle/macos/Vibranium.app
   xcrun stapler validate target/release/bundle/dmg/Vibranium_*_aarch64.dmg
   ```

   `scripts/desktop-sign-mac.sh --profile vibranium-notary <Vibranium.app | Vibranium.dmg>` signs one bundle on its own.

5. **For CI, later.** In Keychain Access › My Certificates, export the Developer ID Application certificate with its key as a `.p12` with a password. Then set the secrets and remove the exported file:

   ```sh
   base64 -i DeveloperID.p12 | gh secret set APPLE_CERTIFICATE
   gh secret set APPLE_CERTIFICATE_PASSWORD
   gh secret set APPLE_API_ISSUER --body "<ISSUER-UUID>"
   gh secret set APPLE_API_KEY --body "<KEYID>"
   gh secret set APPLE_API_KEY_P8 < AuthKey_<KEYID>.p8
   ```

   The desktop release job's `scripts/desktop-ci-keychain-mac.sh` imports the `.p12` and stores the notary profile in a temporary keychain made the default, then runs the same scripts; it prints no secret and removes the decoded files. No `APPLE_SIGNING_IDENTITY` is needed: the sign script finds the one Developer ID identity. Until these secrets exist, the macOS dmgs are `desktop-unsigned-<target>` workflow artifacts and are not published (D1742). Meanwhile the maintainer signs both dmgs locally with the steps above (`--profile vibranium-notary`, and `--target x86_64-apple-darwin` for Intel) and attaches them to the GitHub Release by hand under the release job's names, `Vibranium-<target>.dmg` and its `.sha256`, before the release notes go up. The site links the releases page, not a `latest/download/` URL, so a release without them shows no dmg rather than a dead link; every release repeats this step until CI signs. Those have no build attestation; the checksum and Gatekeeper's notarisation check verify them (D1883).

### Windows and Linux, later (D1607)

- Windows: NSIS `.exe` (x64, arm64) and `.msi` (x64), WebView2 bootstrapper embedded, Windows 10 1809 or later. Signing through Azure Trusted Signing when Sarath sets it up.
- Linux: `.deb` and AppImage (x64, arm64) on webkit2gtk-4.1 (Ubuntu 22.04+, Debian 12+, Fedora 38+). The AppImage bundles WebKitGTK (LGPL-2.1), so it carries a notice and a source pointer: `scripts/desktop-linux-notices.sh` copies the LGPL-2.1 text and the WebKitGTK package's copyright file from the build system and writes `SOURCE.txt` naming the exact package version and where its source is, and `tauri.linux.conf.json` puts them under `/usr/share/doc/vibranium/` in the AppImage (D1885). Run it before a local AppImage build.
- The CI `gates` and `selftest` jobs and the nightly mutants job install the WebKitGTK development packages, since `vc-desktop` is a workspace member: `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev` (D1741, D1750). dist builds only the packages it ships (`precise-builds = true`), so the release's Linux and musl runners never build `vc-desktop` (D1750).

### Release job (D1608, D1609)

A reusable `.github/workflows/build-desktop.yml`, added as a cargo-dist custom global-artifacts job (`global-artifacts-jobs = ["./build-sdk-packages", "./build-desktop"]`); `release.yml` is regenerated with `dist generate`, never edited by hand. It uploads `artifacts-desktop-<target>` with SHA-256 checksums and attestations. Signing runs only when its secrets exist.

What it builds (D1742): macOS arm64 (`macos-15`) and x64 (`macos-15-intel`) with `scripts/desktop-bundle-mac.sh`, signed and notarised when the Apple secrets exist and then uploaded as `artifacts-desktop-<target>` (`Vibranium-<target>.dmg`, its `.sha256` and an attestation), which the GitHub Release takes. Windows (NSIS on x64 and arm64, MSI on x64, the WebView2 bootstrapper embedded) and Linux (deb and AppImage on x64 and arm64) build with `cargo tauri build` and stay unsigned `desktop-unsigned-<target>` workflow artifacts, as does an unsigned macOS build; the release never takes them. The Windows and Linux jobs are `continue-on-error`, so only the macOS bundle can hold the release back (D1750). From 0.5.0 they upload `artifacts-desktop-<target>` too, so the release takes them: `Vibranium-<target>-setup.exe` (and `.msi` on x64), unsigned, as a preview, and `Vibranium-<target>.deb` and `.AppImage`, each with a `.sha256` and an attestation (D1885). `sdk-unpack-vc.sh` falls back to `7z` where Git Bash has no `unzip`.

Budgets (D1609): binary at most `vc` + 12 MB; dmg at most 40 MB; NSIS at most 40 MB; MSI at most 45 MB; deb at most 35 MB; AppImage at most 120 MB; idle RSS at most 200 MiB; first paint within 1.5 s. `scripts/desktop-budgets.sh` checks the sizes in each build, with `vc` from the same release's build artifact; idle RSS and first paint need the app running and wait for the e2e smoke (D1743).

## Testing (D1610)

- **Unit, in the crate:** lifecycle transitions (switching or quitting with runs in flight asks; cleanups are awaited; a deep link while switching waits), the `navigation::decide` table, the deep-link parser (3 accepted forms, at least 8 refusals), the recent list (dedupe, cap 10, newest first, prune), a tolerant `state.json`, notice text that holds no value, the menu model (no accelerator takes a page chord; every page item names a palette ID), the login-env parser and timeout, a startup file's left-over program that holds the output (D1824), held projects across links and starts (D1819), the plain and lexical path forms (D1820), the start's fallback (D1822), the unsaved-edits answer and `Input::Kept` (D1823), and the empty frames (D1825).
- **Server:** `RunNotice` (Started then Ended for `Run`, `RunLoad` and scheduled runs; an unread channel keeps every notice and a closed one never stalls a run), `WatchFiles` (an edit arrives within the debounce; closing the stream or shutting down ends the watch; a fifth watch is refused until one ends) and the scheduler's stop (it waits for a scheduled run's cleanup, and gives up after its grace).
- **Config:** `crates/apps/desktop/tests/release_config.rs` pins dist's `precise-builds`, the `selftest` job's WebKitGTK step and the `continue-on-error` of the Windows and Linux bundle jobs (D1750).
- **Web:** vitest for the `vc:command` listener, the watch-driven refresh (`reloadOnChange`) and the watch's visibility and refusal handling.
- **Smoke e2e (D1745):** `.github/workflows/desktop-e2e.yml`, for a pull request that touches the app, nightly and on demand. `tauri-driver` launches a debug `vc-desktop` on a new project on Linux (WebKitWebDriver, xvfb) and Windows (the WebView2 version's msedgedriver); `scripts/desktop-e2e.mjs` passes when the window shows `/client` on `127.0.0.1` with no token in the URL, the title `API client · Vibranium` and the Spaces rail. macOS has no WKWebView WebDriver: it gets a build, the unit tests and a manual release checklist.

## PR plan

0. Docs: this file, Round 164, PRD R45, `ui.md`, the LLD.
1. Server: `RunNotice`.
2. Proto and server: `WatchFiles`.
3. Web: the watch refresh and the `vc:command` listener.
4. Engine: `EngineBuilder::login_environment`.
5. The desktop skeleton: crate, `tauri.conf.json`, bind, window, navigation lock, graceful close, `launch_plugin`. With the arch-tests row and `deny.toml` entries Sarath approved (D1615).
6. macOS packaging and signing: bundle config, icons, `scripts/desktop-bundle-mac.sh` and `scripts/desktop-sign-mac.sh`, a signed and notarised dmg (D1616).
7. Lifecycle, state and projects. Done (D1618, D1731–D1735, D1738); start-up without a picker, the Scratch Pad and `RequestShell` are #193's PR 12, done (D1747–D1749).
8. Menus, `vc:command` dispatch, tray, title bar, Check for Updates. Done (D1619, D1739, D1740).
9. Notifications and deep links. Done (D1619, D1736, D1737).
10. The release job, Windows and Linux bundles. Done (D1741–D1744); the first tagged release runs it.
11. E2E smoke and its CI job. Done (D1745).
12. Docs site, help pages and changelog.
