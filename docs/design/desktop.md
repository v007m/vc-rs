# The desktop app: `vc-desktop` on Tauri 2 (#98)

Status: approved by Sarath on 22 December 2026 (Round 164, D1590–D1619), with every recommendation of the design draft. It supersedes D744's deferral. macOS comes first: a signed and notarised dmg for arm64 and x64. Windows and Linux builds follow later.

## Goal and scope

Ship the web UI as a desktop app. It is one `vc-desktop` binary that runs the engine and `vc-server` in its own process, and a native window that shows the same page `vc ui` serves. The page does not change: it talks to the engine over the same guarded loopback Connect transport (D745), and it never calls the shell.

The desktop adds what a browser tab cannot:

- a native folder picker and a list of recent projects;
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

1. `vc_engine::launch_plugin(std::env::args_os())` comes first. When `vc-desktop` is started as the Linux plugin launcher, it acts as one and never reaches Tauri (D1606).
2. Build the runtime.
3. Read the state file.
4. Build the engine with `plugin_launcher(current_exe)` and the login environment (D1605). The login shell (`$SHELL -i -l -c`, 3 s limit, then killed) is asked while the folder is picked. Its variables are printed with `env -0` between two marks, so whatever the startup files print is skipped. `_`, `PWD`, `OLDPWD` and `SHLVL` are left out. A shell that fails or is late gives none (D1617).
5. Bind.
6. Open the window.

The lifecycle is a pure state machine, `transition(state, input) -> (state, commands)`, as the project rules require:

- **States:** `Starting`, `Serving { project, port }`, `Switching`, `Quitting { runs }`.
- **Inputs:** open project, deep link, run started or ended, close requested, quit requested, confirm answered, server stopped.
- **Commands:** bind, open window, navigate, show dialog, notify, stop server, exit.

Workers carry out the commands. All of it is unit-tested without a webview.

## Window features

### Projects (D1594, D1595)

- File › Open Project… (⌘O) shows a native folder picker (`rfd`, not `tauri-plugin-dialog`, which pulls in `tauri-plugin-fs`).
- New Project… is a folder pick, after which onboarding's Init runs (D716).
- File › Open Recent lists up to 10 projects, newest first. Missing folders are greyed and pruned.
- One window and one engine per running app. Open Project, a deep link, a macOS file-open and a second launch all go to the running instance (`tauri-plugin-single-instance`).
- Switching projects asks first when runs are in flight ("Stop 2 runs and run their cleanups?"). It then stops the server gracefully, builds a new engine and binds again, with new secrets, on the same port.
- `<app data dir>/state.json` keeps the recent projects, the last port and the window frame. One task owns it, because locks are banned. It is not part of the user config. A file that does not parse gives the defaults, and so does each field of the wrong shape on its own: a relative path, port 0 or past 65535, a frame with no size (D1618). At start the app loads it, prunes the folders that are gone, puts the project's root first, binds the last port if it is still free (else any free port) and saves it back through a temporary file and a rename.

### Menus (D1597, D1598)

- **App:** About, Settings… (⌘,), Quit.
- **File:** Open Project… (⌘O), New Project…, Open Recent, Close Window (⇧⌘W, because ⌘W is the page's tab close, D493).
- **Edit:** the standard roles, which WKWebView needs for copy and paste.
- **View:** the four spaces of the rail (⌘1–⌘4, the page's own keys) and Command Palette (⌘K); Settings is App › Settings… (⌘,) (D1619). Reload (debug builds only).
- **Window**, and **Help** (Documentation, Report an Issue, Check for Updates…).
- The page's own chords (⌘T, ⌘W, ⌘↵) are never menu accelerators.

A menu item that acts on the page is sent one way: the shell runs a fixed `window.dispatchEvent(new CustomEvent('vc:command', {detail: '<id>'}))` through the webview's native eval, which page CSP does not govern. The IDs come from the palette registry (`web/src/lib/shell/commands.ts`). The page ignores IDs it does not know, and it still has no way to call the shell.

### File watching (D1601)

Watching belongs to the server, so `vc ui` gets it too. `EngineService.WatchFiles` is a server stream over `Engine::watch()` (the `FileWatcher` port, notify per D190, 200 ms debounce). It streams batches of changed definition paths. The web UI refreshes the tree and the diagnostics, and an open editor whose file changed shows the existing Reload / Keep mine choice (D475). There is no desktop-only watcher.

### Run notices and notifications (D1600)

`EngineApi::run_notices(mpsc::Sender<RunNotice>)` is the seam. The server sends `Started` and `Ended { kind, outcome, run, duration, label }` for every `Run`, `RunLoad` and scheduled run, with `try_send`, so a full or closed channel never holds a run back. `kind` is run, load or scheduled; `label` is the selector, the scenario or the schedule ID.

The desktop posts a native notification through `tauri-plugin-notification`, from Rust only:

- when a person's run ends while the window is not focused;
- always, for a scheduled run.

The text is the outcome, the duration and the label, never a value: "Run failed" over "users.crud · 4.2 s", with "All tests" for an empty selection. The notices wait in a channel of 64 (D1619). The same channel feeds the "runs in progress" count that quit, switch and the tray use. Runs an agent starts over `/mcp` do not pass through `EngineApi`, so they are not counted.

### Deep links (D1602)

The scheme is `vibranium://`, since `vc` is short enough to collide with another app.

- `vibranium://open?project=<absolute path>`, optionally with `&view=` one of `/runs/<id>`, `/tests/<fileId>` or `/client`.
- A deep link only navigates. It never runs, writes or sends anything.
- A project not in the recent list asks first.
- Relative paths, `..`, unknown views, extra keys, over-long input and malformed URLs are dropped with a notice.

### Tray and close (D1603)

- The tray menu: Show Vibranium, Open Recent, "N runs in progress" (a disabled label), Quit.
- Closing the window hides it to the tray while the project has schedules or runs are in flight, so D520's schedules keep firing. Otherwise the app quits on Windows and Linux, and stays in the Dock on macOS.
- Quit with runs in flight asks, then stops gracefully.
- On Linux the tray needs libayatana-appindicator. Without it there is no tray.

### Title bar (D1599)

A custom drag region needs `data-tauri-drag-region`, which works through IPC, and the page has none. So the native title bar stays, transparent with a hidden title on macOS. This supersedes D513's traffic lights in the rail, for the desktop only. The web UI draws no traffic lights, so it does not change.

### Updates (D1604)

No auto-updater in v1. It would need an updater keypair, a hosted `latest.json` and signed builds, and it would check in the background, against D1021. Help › Check for Updates… asks GitHub on demand through `Engine::newer_release`, as `vc version --check` does, and opens the release page.

## Security (D1593, D1596)

1. **Loopback only.** `ServerBuilder` binds `127.0.0.1`, and the desktop has no host option. The webview uses the `127.0.0.1` literal, never `localhost`.
2. **Port.** The token is the secret, the port is not. The first launch takes a free port. Later launches reuse the last port (from `state.json`) and fall back to a free one when it is taken. A stable port keeps the page's origin, so D528's `localStorage` prefs survive restarts. A squatter on the old port only causes the fallback, because the webview only navigates to a port the app bound itself.
3. **Token.** Every bind (each launch and each project switch) makes new launch, session and agent secrets. The launch URL never leaves the process: it is not printed or logged, and the navigation handler never logs a full URL. The server's 303 removes it from history. The cookie stays HttpOnly and SameSite=Strict.
4. **CSP.** The server's header does not change (D311). `app.security.csp` in `tauri.conf.json` is the same strict policy, for any asset Tauri itself would serve. There are none, because no `frontendDist` is embedded.
5. **No IPC.** No capability files, `withGlobalTauri: false` and no `invoke_handler`. The page's origin is remote to Tauri, so its ACL refuses every IPC call, plugin calls included, even though `__TAURI_INTERNALS__` is injected. The plugins (notification, deep-link, single-instance, opener) are used from Rust only. There is no `shell`, `fs`, `http`, `updater` or `dialog` plugin. The desktop's own writes go only to `state.json`.
6. **No remote content.** `on_navigation` allows only `http://127.0.0.1:<bound port>/…`. An `https:` link is cancelled and opened in the system browser from Rust (`tauri-plugin-opener`). Every other scheme is refused, and so are new windows and downloads. Devtools are only in debug builds.
7. **GUI environment (D1605).** An app started from the Dock gets launchd's minimal `PATH` and none of the user's shell variables, so `${secret.X}` from the env provider (D163) would be empty and `git`, `node` and `npm` would not be found. On macOS and Linux the desktop reads the login shell's environment once at start (`$SHELL -l -i -c 'env -0'`, 3 s limit, as VS Code does). It hands that to the engine through `EngineBuilder::login_environment`, laid over the process environment for `${env.*}`, env secrets and every program the engine starts. `std::env::set_var` is not an option: it is unsafe in edition 2024, and `unsafe_code` is forbidden.
8. **Keychain on macOS.** The cache key `vc` keeps in the keychain is read by a binary with a different code signature, so the first read asks once (Always Allow). Unsigned builds ask again after every rebuild.

## Crate and layering (D1592)

- `crates/apps/desktop`, package and binary `vc-desktop`, `publish = false`, `[package.metadata.dist] dist = false`, `[lints] workspace = true`.
- `build.rs` runs `tauri-build`. `tauri.conf.json` and `icons/` sit beside it.
- Modules, each at most 400 lines: `main.rs` (thin), `lifecycle.rs` (the pure state machine), `state_file.rs`, `recent.rs`, `navigation.rs` (pure: allow, open outside or refuse), `deep_link.rs` (a pure parser), `menu_model.rs` (menus as data, then a thin muda adapter), `notices.rs` (a `RunNotice` as text), `login_env.rs`, `tray.rs` and `error.rs` (a `thiserror` `DesktopError`; no `anyhow`).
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
- `[advisories] ignore`: RUSTSEC-2026-0370 (`zvariant` 5), RUSTSEC-2026-0371 (`zbus_names` 4) and RUSTSEC-2026-0372 (`zvariant_derive` 5), unmaintained since zbus 6 took them in, and reached only through zbus 5 on Linux. They go when the plugins move to zbus 6.
- `openssl-sys` stays banned: there is no updater and no native-tls.

## Packaging and signing

### macOS first (D1607, D1612)

- `mise run desktop:mac` (`scripts/desktop-bundle-mac.sh`) builds the web UI, then the `.app` with `cargo tauri build --bundles app` (tauri-cli is pinned in `mise.toml`), then the `.dmg` with `hdiutil`: the app beside a link to `/Applications`, in `target/release/bundle/dmg/Vibranium_<version>_<arch>.dmg`. Product "Vibranium", bundle id `io.github.v007m.vibranium`.
- Tauri's own dmg step is not used (D1616): it lays the window out by driving Finder through AppleScript, which a headless or CI session cannot do, and it would pack the app before the app is signed. With `--profile <notary profile>` the script signs, notarises and staples the app first, makes the image from that app, then signs, notarises and staples the image.
- A `.app` in a `.dmg`, for arm64 and x64. macOS 12 or later. A local build is for the host's architecture; the x64 and universal builds come with the release job.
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
   gh secret set APPLE_SIGNING_IDENTITY --body "Developer ID Application: <Name> (<TEAMID>)"
   gh secret set APPLE_API_ISSUER --body "<ISSUER-UUID>"
   gh secret set APPLE_API_KEY --body "<KEYID>"
   gh secret set APPLE_API_KEY_P8 < AuthKey_<KEYID>.p8
   ```

   The desktop release job imports the `.p12` into a temporary keychain and runs the same script. Until these secrets exist, CI artifacts are named `-unsigned` and are not published for macOS.

### Windows and Linux, later (D1607)

- Windows: NSIS `.exe` (x64, arm64) and `.msi` (x64), WebView2 bootstrapper embedded, Windows 10 1809 or later. Signing through Azure Trusted Signing when Sarath sets it up.
- Linux: `.deb` and AppImage (x64, arm64) on webkit2gtk-4.1 (Ubuntu 22.04+, Debian 12+, Fedora 38+). The AppImage bundles WebKitGTK (LGPL-2.1), so it carries a notice and a source pointer.
- The CI `gates` job then needs the WebKitGTK development packages: `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev`. Sarath approves that step.

### Release job (D1608, D1609)

A reusable `.github/workflows/build-desktop.yml`, added as a cargo-dist custom global-artifacts job (`global-artifacts-jobs = ["./build-sdk-packages", "./build-desktop"]`); `release.yml` is regenerated with `dist generate`, never edited by hand. It uploads `artifacts-desktop-<target>` with SHA-256 checksums and attestations. Signing runs only when its secrets exist.

Budgets, checked in that job: binary at most `vc` + 12 MB; dmg at most 40 MB; NSIS at most 40 MB; MSI at most 45 MB; deb at most 35 MB; AppImage at most 120 MB; idle RSS at most 200 MiB; first paint within 1.5 s.

## Testing (D1610)

- **Unit, in the crate:** lifecycle transitions (switching or quitting with runs in flight asks; cleanups are awaited; a deep link while switching waits), the `navigation::decide` table, the deep-link parser (3 accepted forms, at least 8 refusals), the recent list (dedupe, cap 10, newest first, prune), a tolerant `state.json`, notice text that holds no value, the menu model (no accelerator takes a page chord; every page item names a palette ID), and the login-env parser and timeout.
- **Server:** `RunNotice` (Started then Ended for `Run`, `RunLoad` and scheduled runs; a full channel never stalls a run) and `WatchFiles` (an edit arrives within the debounce; closing the stream or shutting down ends the watch).
- **Web:** vitest for the `vc:command` listener and the watch-driven refresh.
- **Smoke e2e:** `tauri-driver` on Linux (xvfb) and Windows, path-filtered and nightly. macOS has no WKWebView WebDriver: it gets a build, the unit tests and a manual release checklist.

## PR plan

0. Docs: this file, Round 164, PRD R45, `ui.md`, the LLD.
1. Server: `RunNotice`.
2. Proto and server: `WatchFiles`.
3. Web: the watch refresh and the `vc:command` listener.
4. Engine: `EngineBuilder::login_environment`.
5. The desktop skeleton: crate, `tauri.conf.json`, bind, window, navigation lock, graceful close, `launch_plugin`. With the arch-tests row and `deny.toml` entries Sarath approved (D1615).
6. macOS packaging and signing: bundle config, icons, `scripts/desktop-bundle-mac.sh` and `scripts/desktop-sign-mac.sh`, a signed and notarised dmg (D1616).
7. Lifecycle, state and projects.
8. Menus, `vc:command` dispatch, tray, title bar, Check for Updates.
9. Notifications and deep links.
10. The release job, Windows and Linux bundles.
11. E2E smoke and its CI job.
12. Docs site, help pages and changelog.
