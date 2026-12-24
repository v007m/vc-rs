# Capture mode (#187)

The docs pictures (`mise run screenshots`, `site/scripts/screenshots.mjs`) come from live runs against `vc demo`. A live run measures time, so two takes used to differ: when each run started and ended, how long each test and call took, the order files finished in, the TUI's random seed, and the demo's `date` and `x-vc-demo-pid` headers. `site/scripts/screenshots/history.mjs` rewrote the stored history afterwards to hide that. Capture mode makes the engine itself repeat, so the script needs no rewrite. Decisions D1651–D1667 (Round 169).

## Turning it on

`VC_CAPTURE` in the environment. It has no flag: it exists for the docs pictures and is documented in `CONTRIBUTING.md`. `vc-cli` reads it in two places and nowhere else (`crates/apps/cli/src/capture.rs`):

- `project::launcher`, which every project engine passes through, hands the builder `EngineBuilder::capture(Capture)`.
- `vc demo start` passes `--capture` to `vc-demo`.

| Value | Meaning |
| --- | --- |
| unset, empty or `0` | off |
| `1`, or text that is not a number | on, the clock starting at 2026-11-02 09:30 UTC (`Capture::DEFAULT_START_MS`) |
| any other number | on, the clock starting that many milliseconds after the Unix epoch |

It is among the `VC_*` names vc reads (`OTHER_VC` in `config_sources.rs`), so setting it raises no V4020.

`Capture` is a small value type in `vc-engine` (`capture.rs`). The engine holds `Option<Capture>`; there is no global.

## What it changes

| Part | Without capture | With capture | Where |
| --- | --- | --- | --- |
| Clock | `SystemClock` | `SteppingClock`: the start, moved on 1 ms by each read of the time; the date does not move it. A clock given to the builder still wins. A load run's CPU use and length are timed by `Engine::wall`, still the system clock (D1664) | `vc-adapter-system`, chosen in `builder_ports::clocks` |
| Timings | measured | the run's `EventBus` rewrites each `Exchanged` exchange's timing and each `TestFinished` duration before it numbers the event, so the console, the history, the reports, the snapshot and every watcher (TUI, web UI) see the same stand-ins. A timing check reads its phase's share of its call's stand-in, and a failed one's message says so (D1665). An ad hoc call's report gets the same stand-ins (D1666) | `EventBus::spawn_rewriting` (vc-executor), `steady.rs` and `Engine::steadied` (vc-engine) |
| Scheduling | files start together; `concurrency` instances at once | one test at a time, each file waiting for the one before it in plan order | `RunOptions::in_plan_order`, the run shell's `start_files` |
| Seed | fresh unless `--seed` | 42 unless `--seed` | `Engine::seed_or_captured` in `prepare` |
| Live run start | the system time | the web UI's live run names the start the engine's clock gives (`WireFeed::starting_at(engine.now_ms())`, D1663) | `vc-server`'s `run_stream.rs` |
| Demo | the `date` hyper writes and its own pid | `date: Mon, 02 Nov 2026 09:30:00 GMT` and `x-vc-demo-pid: 4242`; `vc demo start` then expects pid 4242 | `vc-demo --capture` (`capture.rs`), `crates/apps/cli/src/demo.rs` |

The stand-ins depend only on what they time (FNV-1a, as the TUI frames of D1579): a call takes 12 to 71 ms keyed by its method and URL, with `dns`, `connect` and `tls` (when they happened) at 10, 15 and 20% of that, the first byte at 85% and the download at 10%; a test instance takes three times that range, keyed by its test, instance and attempts; an instance that never ran keeps zero. Checks run inside the executor before the bus, so `expect.timing` still judges the measured times; the bus then shows each timing check's reading as its phase's share of its call's stand-in, remembered from the call's `Exchanged` event, and rewrites a failed one's `got …` in its test's failure (D1665). A phase that did not happen reads 0 and stays 0; an `ai` api's token phases have no stand-in and stay measured.

The clock moves on every read rather than holding still so runs in one process start at different times and a run has a length. A step of 1 ms keeps a read that a timer makes (a poll, a load tick) from moving anything shown in seconds or minutes.

## Out of scope

- **Load runs.** `crates/loadtest` runs on `tokio::time`, so a live load run's counts and percentiles differ from take to take. Its Hosts CPU and its stored length are timed by `Engine::wall`, the system clock, not the stepping one, so they stay true; its start is still the engine's clock (D1664). The TUI's Load picture stays a frame (D1576), and the screenshot script no longer stores a TUI load run, so History has none to show. The web UI's `load` and `load-report` pictures still come from a live load run and are the one part of `mise run screenshots` that does not repeat.
- **The reporters' stopwatch.** A test's start offset in CTRF and in the run snapshot stays measured; no picture shows it.
- **The scheduler.** `vc ui`'s scheduler reads the system clock for due times; no picture shows a scheduled run.
- **Live streams.** A `sse` or `websocket` message's offset (`at_ms`) is measured on the stepping clock but read as often as messages come.

## The screenshot script

Every `vc`, `vc tui`, `vc ui`, `vc mcp` and `vc demo` the script starts has `VC_CAPTURE` set (`vcEnv(at)` in `project.mjs`). Each step that stores runs starts its clock at a fixed time, 47 minutes apart from 09:30 (`stepAt(n)`): `vc run` at 09:30, `vc run --failed` at 10:17, the TUI's run at 11:04, the History session and `vc report` at 11:51. The web UI and its browser sit at 13:30 (`NOW`), the agent pictures included, so their dates no longer follow the real day. The web UI's load run has a session of its own, so the live run after it starts at a time no load tick moved. `history.mjs` and `terminals.mjs`'s duration and group rewriting are gone. The live picture holds its end-of-run toast, which would leave after 3.2 s of real time, until both themes are taken (D1667).

## Tests

- `stepping_clock.rs`: the clock suite, one step per read, the date not moving, two clocks from one start reading alike.
- `bus_tests.rs`: a rewriting bus hands every subscriber the rewritten event, numbered as published.
- `order_tests.rs` (executor shell): files in plan order start one after another; without it the quick file finishes first.
- `steady_tests.rs` and `capture_tests.rs` (engine): stand-ins and their ranges; two captured runs give the same events, history start and end, and seed 42; plan order; a captured call's time.
- `vc-demo`'s `capture.rs`: the fixed `date` and pid; the CLI's unit test that it expects the pid the demo names.
- `run_stream_clock_tests.rs` (vc-server): a captured engine's run streams the start its clock gives.
- `crates/apps/cli/tests/e2e/capture.rs`: two captured `vc run`s print and store the same, and `VC_CAPTURE=<ms>` sets the start.
