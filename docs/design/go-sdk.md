# The Go SDK (#209, part of #168)

Status: approved by Sarath on 1 January 2027 (Round 181, D1886–D1904), with every recommendation of the questions at the end: `go.yaml.in/yaml/v3` reads YAML (Q1); a project gets `vc` through `vibranium-install`, with `github.com/ulikunitz/xz` confined to the installer (Q2); `vc build` supports Go, as the last step (Q3); a `release.yml` job pushes the `sdks/go/v…` tag with `GITHUB_TOKEN` (Q4); typed apis take required vars positionally and optional ones in a struct (Q5); and the steps of §11 land in three PRs, G0–G1, G2–G4 and G5–G7 (Q6). The LLD's SDKs section, `cli-workflow.md` and the PRD's R27/R28 rows are updated in the PRs that build each part. Refinements made while building G2–G4 are Round 182 (D1905–D1908), and those of G5–G7 Round 183 (from D1909).

Sources: D26, D33, D334–D341, D1044–D1139, D1504, D1868–D1880; `docs/design/lld.md` § SDKs; `docs/design/cli-workflow.md` (`vc sdk serve`, `vc sdk generate`, `vc build`); `sdks/typescript/src/**`, `sdks/python/src/vibranium/**`, `sdks/python/pytest-vibranium/**`, `sdks/contract/**`; `crates/engine/src/sdk_generate*.rs`, `crates/model/src/source.rs` (`BUILD_ROOTS`), `crates/apps/cli/src/{sdk_generate,build,build_detect}.rs`; `.github/workflows/{ci,build-sdk-packages}.yml`; `site/src/content/docs/guides/{typescript,python}-sdk.mdx`.

## 1. Goal and scope

The Go SDK lets Go teams write vc tests and apis in Go, run them with `go test` beside their YAML tests, and drive the engine from Go. Like the TypeScript and Python SDKs it holds **no engine logic**. A builder writes the same tree a `*.test.yaml`, `*.api.yaml` or `*.load.yaml` holds. The SDK sends that tree as overlay files to a `vc sdk serve` sidecar over stdio, and the engine compiles, plans and runs it exactly as it runs YAML (D334, D335).

In scope, mirroring the TypeScript and Python cores:

1. **Builders** over every key of `schema/{test,api,load}.schema.json`, with `Raw` and `FromYAML` escape hatches (D1090).
2. **The sidecar client**: the same JSON-RPC 2.0 protocol with `Content-Length` framing and the same limits (D1044, D1047). It covers `Project` with `Add`, `Check`, `Plan`, `Run`, `Export`, `Files`, `Call`, `ListRuns` and `GetRun`, plus mapped diagnostics and tier-3 inline callbacks (D340, D1070–D1075).
3. **`go test` integration** (`vctest`): one subtest per vc test instance, with `-run`, `-count`, `-timeout`, `-v`, `-json` and IDE test explorers working unchanged (D338).
4. **`vc sdk generate --lang go`**: typed api functions and hook names (D337).
5. **`vc build` for Go** (D335), as the last step (Q3).
6. **Packaging** as a Go module in the monorepo: tags, binary discovery and an installer.
7. **Docs** (a guide page) and **CI** (an `sdk-go` job and a Go leg in the contract suite, D339).

Non-goals (YAGNI; none of these exist in TypeScript or Python either, or Go has no equivalent):

- No async or channel-first API. The API is synchronous and goroutine-safe, with `context.Context` for cancellation, as Python is thread based (D1110).
- No Ginkgo, testify or gotestsum integration. `vctest` uses only `testing`.
- No response-path types in generated code. Python has none yet either (D1134).
- No Go editor plugin or gopls integration. D1868 covers TypeScript only.
- No tier-2 hooks in Go. Tier 2 stays `hooks/*.ts` in QuickJS, and Go names those hooks only through typed constants.
- No bundling of `vc` inside the module, and no `PATH` lookup (D334, D1082).
- No new engine concepts, V-codes or RPCs. The engine changes only in the three places that list languages today: overlay roots, the `vc sdk generate` renderers and `vc build` detection.

## 2. How it mirrors TypeScript and Python

| Concern | TypeScript (`sdks/typescript`) | Python (`sdks/python`) | Go (`sdks/go`) |
| --- | --- | --- | --- |
| Package | npm `@v007m/vibranium-sdk` | PyPI `vibranium` | module `github.com/v007m/vc-rs/sdks/go`, package `vc` |
| Builder style | immutable `Node`, camelCase methods | immutable nodes, snake_case methods | immutable value types, PascalCase methods with Go initialisms (`BaseURL`, `APIs`) |
| Plain data | object literals (ordered) | dicts (ordered) | `vc.Obj(k, v, …)` (ordered) or `vc.Map` (keys sorted) |
| Keyword clashes | none | trailing `_` (`is_`, `in_`) | none: exported names never clash |
| Call sites | first stack frame outside the SDK (D1052) | same | same, via `runtime.Callers`, skipping the module's own frames |
| YAML out | `yaml` 2.9.1, house style (D1057) | hand-written, byte-identical | hand-written, byte-identical (`internal/yamlout`, a port of `_emit.py`/`_yamlstr.py`, held to the Python SDK's `emit_corpus.json`; its trees with a lone surrogate, which a Go string cannot hold, are skipped) |
| YAML in (`fromYaml`, source map) | `yaml` | PyYAML | `go.yaml.in/yaml/v3` (Q1) |
| engine.v1 types | protobuf-es, internal (D1054, D1055) | protoc python/pyi, internal | buf `protoc-gen-go` in `internal/gen/enginev1` (and `resultsv1`, which it imports), protojson |
| Runtime deps | 2 | 2 | 2 (`google.golang.org/protobuf`, `go.yaml.in/yaml/v3`) |
| Concurrency | Promises | threads, `Future`, 64-slot gate | goroutines, a 64-slot semaphore, `context.Context` |
| Cancel | `AbortSignal` (D1065) | `Abort` (D1110) | cancelling `ctx` |
| Run result | Promise plus `.events()` replay (D1062) | `RunHandle.result()` and `.events()` | `*Run` with `Wait()` and `Events() iter.Seq[Event]` replay |
| Warnings | `process.emitWarning` (`VIBRANIUM_CANCEL`, `VIBRANIUM_REFUSED`) | `RuntimeWarning` | `ProjectOptions.OnWarning`; by default one stderr line with the same code |
| Inline callbacks | functions | callables on a 64-thread pool | `func(context.Context, vc.Input) (any, error)` on goroutines, at most 64 at once |
| Overlay root | `.vibranium/build/ts/` | `.vibranium/build/py/` | `.vibranium/build/go/` (engine change, D1891) |
| File ID | drops `.vc`, `.test`, `.spec` (D1049, D1504) | drops `test_`, `_test`, `.vc` (D1111) | drops `.go` and `_test` |
| Binary | `VIBRANIUM_BIN`, else the platform npm package (D1093) | `VIBRANIUM_BIN`, else the wheel's `_bin/vc` | `VIBRANIUM_BIN`, else the install cache for the SDK's version (Q2) |
| Test runner | Vitest and Jest plugins (D1094–D1101) | `pytest-vibranium` (D1121–D1126) | `vctest.Run(t, …)`, subtests (D1897–D1899) |
| Runner selection | framework's `-t`, shards | `-k`, node IDs, xdist | `-run` (subtest paths) |
| Typed apis | `vc.gen.ts` (D1077) | `vc_gen/` (D1078, D1134) | `vcgen/<pkg>/` (D1900) |
| `vc build` entry | `node <bin> build` (D1079) | `<python> -m vibranium build` (D1080) | `go run …/cmd/vibranium-build build` (D1901, Q3) |
| CI | `sdk-typescript` | `sdk-python` | `sdk-go`, plus a Go leg in `sdk-contract` |
| Guide | `guides/typescript-sdk.mdx` | `guides/python-sdk.mdx` | `guides/go-sdk.mdx` |

## 3. API sketch

### 3.1 Module layout

```
sdks/go/
  go.mod                       module github.com/v007m/vc-rs/sdks/go  (go 1.26)
  buf.gen.yaml                 protoc-gen-go → internal/gen, go_package set by managed mode (D1055's pattern)
  .golangci.yml
  vc/                          public: builders, values, matchers, Project, Run, errors
  vctest/                      public: go test integration
  internal/gen/enginev1/       generated engine.v1 types (never exported, D1054)
  internal/gen/resultsv1/      generated results.v1 types, which engine.v1 imports
  internal/deps/               the dependency allow-list test
  internal/rpc/                framing, JSON-RPC client, sidecar process
  internal/yamlout/            house-style emitter
  internal/yamlin/             YAML 1.2 core-schema reader with positions (FromYAML, source map)
  internal/fakevc/             the fake `vc sdk serve` the tests re-exec
  cmd/vibranium-build/         the `vc build` entry (Q3)
  cmd/vibranium-install/       fetches a verified vc into the cache (Q2)
```

### 3.2 Values, matchers and checks

```go
package vc

type Valueish = any                 // plain data, templates, matchers, builders, nested
type Map = map[string]any           // written with keys sorted bytewise
type Object struct{ /* ordered pairs */ }
func Obj(pairs ...any) Object       // keeps order; odd count or non-string key → BuildError

type Template struct{ /* ${…} */ }
func V(name string) Template        // ${var.name}
func Env(name string) Template
func Secret(name string) Template
func Example(column string) Template // "" is the whole row, as Item, Step's path
func Item(path string) Template
func Iteration(key string) Template
func Response(path string) Template
func Request(path string) Template
func Step(id, path string) Template
func ToolValue(path string) Template // ${tool.…}; Tool is the tools builder
func RunValue(key string) Template   // ${run.…}; Run is the engine call
func Generator(id string) Template
func Dataset(id string) Template
func (t Template) Pipe(name string, args ...any) Template // literal args; a bad one is a BuildError
func Expr(cel string) Object         // {$cel: …}
func FileValue(path string) Object   // {$file: …}; File is the file builders' interface
var Fake FakeNS                      // vc.Fake.Internet.Email(), vc.Fake.Person.Name()

var Is Matchers                      // vc.Is.Gt(0), vc.Is.Type("string"), vc.Is.Lt("300ms"); Exists/Absent, Empty/NotEmpty

type Check interface{ check() }
type Subject struct{ /* path */ }    // Equals, Gt, Gte, Lt, Lte, Type, Contains, Matches, …
func Status(codes ...Valueish) Check
func Body(path string) BodyPath     // a Subject, and as a value ${response.body.…}
func Header(name string) Subject
func Timing(phase string) Subject
func Schema(ref Valueish) Check
func CEL(label, expr string) Check
func BodyEquals(v Valueish) Check     // also Errors, RPCError (a jsonrpc `error`), Messages, AI, Replace
func CheckAt(path []string, v Valueish) Check // any key under expect, as written
func Custom[F Function](f F) Check   // a hook or an inline Go function; entries add up
func Score(label string, scorer Scorer, keys Object) Check   // MatchScorer, NumericScorer, …
func PluginScore(label, scorer string, keys Object) Check     // a scorer a plugin adds (V2328)
func Judge(label, judge, rubric string, keys Object) Check
func Embedding(label, api string, expected Valueish, keys Object) Check
```

### 3.3 Files, tests, actions and apis

```go
type File interface{ Kind() FileKind; Build() (BuiltFile, error) } // TestFileBuilder, APIFileBuilder, LoadFileBuilder

func TestFile(name string) TestFileBuilder
func (b TestFileBuilder) Tags(tags ...string) TestFileBuilder
func (b TestFileBuilder) Tests(tests ...TestBuilder) TestFileBuilder
func (b TestFileBuilder) BeforeAll(actions ...Action) TestFileBuilder   // AfterAll, BeforeEach, AfterEach
func (b TestFileBuilder) Vars(v Valueish) TestFileBuilder               // Profiles, Skip, AllowFailure
func (b TestFileBuilder) Raw(m Valueish) TestFileBuilder                // any YAML keys, as given

func Test(id string, name ...string) TestBuilder
func (b TestBuilder) Call(api any) TestBuilder          // "users#get" or a CallAction
func (b TestBuilder) Vars(v Valueish) TestBuilder
func (b TestBuilder) Examples(rows ...Valueish) TestBuilder
func (b TestBuilder) Before(actions ...Action) TestBuilder              // After
func (b TestBuilder) Expect(checks ...Check) TestBuilder
func (b TestBuilder) Save(v Valueish) TestBuilder
func (b TestBuilder) Repeat(n int) TestBuilder                          // Retry, Timeout, Poll(Polling), Skip, AllowFailure
func (b TestBuilder) Steps(actions ...Action) TestBuilder               // Defaults(Defaults{Auth, Headers, Query, Expect})
func (b TestBuilder) Matrix(cells Valueish) TestBuilder                 // merged; Obj keeps the order
func (b TestBuilder) Summary(s Summary) TestBuilder                     // typed struct, D1344 parity
func (b TestBuilder) Loop(l LoopOptions) TestBuilder                    // D1373 parity
func (b TestBuilder) Tools(t Valueish) TestBuilder                      // ToolResult, ToolResults, ToolCall, ToolError
func SimUser(api string, scenario Valueish, opts ...SimUserOptions) Object // loop.user (D1371)

type Action interface{ action() }
func Call(api string) CallAction                        // .Vars(…), .Save(…), .Expect(…), .ID, .Cache, .ForEach
func Reuse(testID string) OtherAction                   // test: action
func Command(line Valueish, opts ...CommandOptions) OtherAction
func APICall(id string, vars Object) CallAction         // what generated code calls

// Functions: a hook in hooks/*.ts (tier 2) or an inline Go function (tier 3, D340).
type Input = map[string]any
type Function interface {
	Hook | func(context.Context, Input) (any, error)
}
type Hook string                                        // "/hooks/fixtures.ts#seedShop"
func Fn[F Function](f F) OtherAction                    // script: action
func Custom[F Function](f F) Check                      // expect.custom entry
func Func[F Function](f F) FuncRef                      // for BeforeRequest/AfterResponse methods

func APIFile(name string) APIFileBuilder                // BaseURL, Auth, Headers, APIs, BeforeRequest(FuncRef), OpenAPI,
                                                        // GRPC(GRPCService), GraphQL(GraphQLEndpoint), JSONRPC, SSE, AI(AIBlock), Tools
func API(id string, name ...string) APIBuilder          // Get(path), Post(path), …, GraphQL, GRPC, JSONRPC, SSE, AI, NoAI, Body, Cleanup
func LoadFile(name string) LoadFileBuilder              // Stages, Mix, ThinkTime, Expect, Thresholds, AbortOn

func FromYAML(path string) (File, error)                // start from a YAML file as written
func Sourced(f File, path string) File                  // choose the source path (and so the file ID)
```

Tests and actions (G2.4) share their setters through embedded generic key sets, `request[B]`, `runnable[B]` and `actionKeys[B]`, over one `base[B]` that holds the node and how a new node becomes the builder `B` again; so `Test("t").Vars(…)` is still a `TestBuilder`. A test file has no `Defaults` key, so the builder has none; `TestBuilder.Defaults` sets what its `steps` start from. `Polling` and `LoopOptions` are structs whose zero fields are left out.

YAML in (G2.8) is `internal/yamlin`, the only package that imports `go.yaml.in/yaml/v3`. It reads one document with the core schema's plain scalars (as `_yamlload.py`: `yes` stays text, `0o17` and `0x1F` are integers), honours an explicit `!!str`, `!!int`, `!!float`, `!!bool` or `!!null` tag and refuses any other, follows aliases within a budget of 2^20 values and 256 levels, refuses a repeated key, and gives a map key's text. yaml.v3 gives start positions only, so a node runs from its start to the start of the next node at its level. `FromYAML` reads a file's maps as `Object`s in their order. The source map (`vc/sourcemap.go`, unexported until `Project` and `vc build` use it) is `_sourcemap.py`'s: the deepest node at a line and column, and `.map.json` lines aligned to the built tree by key and by list item `id`; as a `CallSite` has no column, each entry's column is 0.

Evals (G2.6) are `vc/scores.go`, `summary.go` and `conversation.go`. `Summary`, `OverallEntry`, `SummaryEntry` and `Distribution` are structs in the schema's key order, their nil and zero fields left out; `Summary.Scores` is a Go map, so its labels are written in key order.

Api and load files (G2.5) are `vc/api.go`, `apifile.go` and `loadfile.go`. A websocket api is `Type(WebSocket)` with `Exchange`; it has no block of its own. Named string and bool types, such as `APIType`, are written as their values.

Matchers and checks (G2.3) are `vc/matchers.go`, `checks.go` and `check_kinds.go`: one generic `matchable[R]` holds every operator, and `Is` (R = `Matcher`) and `Subject` (R = `Check`) embed it. Checks on one path are written once, the later winning, in the order first written; `Custom` entries add up. `vc/hooks.go` holds `Hook`, `Function` and the registry that names each inline function `cb1`, `cb2`, … by its builder value.

Built so far (G2.1): `vc/tree.go`, `node.go`, `values.go`, `template.go`, `fake.go`, `site.go` and `errors.go`. A builder is a `node`, an immutable ordered list of fields, each with the `CallSite` of the setter that wrote it; `Raw` sets keys as written. A `Map` is written sorted and an `Obj` in its order; other string-keyed Go maps are written sorted, slices and arrays of any element type as lists, and every Go integer and float kind as a number (an unsigned one above `math.MaxInt64` keeps its digits). Misuse travels in the tree and becomes a `*BuildError` with its path and call site when the file is built. Go's runtime gives no column, so a `CallSite`'s `Column` is 0 and it is shown as `file:line`. Under `go test -trimpath` a frame's file is module-relative (`example.com/shop/services/users/users_test.go`), not a path on disk, so `Project.Add(f)` refuses it with an error that asks for `Add(f, source)` rather than guess a wrong overlay path.

Methods cannot take type parameters in Go. So the places where TypeScript and Python accept a union (`Call("users#get")` or `Call(users.Get(…))`) take `any`, and a value of the wrong kind becomes a `*BuildError` at the builder call (D1889). The one union that is common and worth checking at compile time, a hook or an inline function, is a generic package function (`Fn`, `Custom`, `Func`) whose constraint is a type set.

### 3.4 Driving the engine

```go
type ProjectOptions struct {
	Root            string            // where vibranium.config.yaml is
	Profile         []string          // default --profile of every run and call
	Sets            map[string]string // default --set (passed sorted)
	Env             []string          // the sidecar's environment; nil means os.Environ()
	OnCallbackError func(err error, entry CallbackEntry)
	OnWarning       func(w Warning)   // nil: one stderr line, code VIBRANIUM_CANCEL / VIBRANIUM_REFUSED
}

func Open(opts ProjectOptions) (*Project, error)        // checks the root; the sidecar starts on first use (D1058)
func (p *Project) Add(f File, source ...string) error   // overlay at .vibranium/build/go/<mirror>
func (p *Project) Check(ctx context.Context) ([]Diagnostic, error)
func (p *Project) Plan(ctx context.Context, opts PlanOptions) (*Plan, error)   // {Line, Tree, Instances, Notices, Planned, Diagnostics}
func (p *Project) Run(ctx context.Context, opts RunOptions) (*Run, error)
func (p *Project) Export(ctx context.Context) (*Export, error)          // {Files, Diagnostics, RunnerOnly}
func (p *Project) Files() map[string]string                             // as the SDK wrote them, no vc
func (p *Project) SiteOf(path string, line, column int) (CallSite, bool)
func (p *Project) FileIDs(kind FileKind) []string                       // the added files of kind's IDs, sorted
func (p *Project) Call(ctx context.Context, api string, vars Map, opts ...CallOptions) (*CallResult, error)
func (p *Project) ListRuns(ctx context.Context, opts ListRunsOptions) ([]*RunSummary, error)
func (p *Project) GetRun(ctx context.Context, id string) (*RunDetail, error)             // "" is the last run
func (p *Project) Close() error

type RunOptions struct {
	PlanOptions                // Selection (Select, Tags, Paths, Grep, IncludeSkipped), Overrides, Repeat
	Seed                string // a decimal uint64; "" lets vc choose
	Concurrency         int
	Bail, Failed, NoCache, Strict bool
	Record              *bool  // nil: recorded, as in TypeScript
	Reports             []string
	Out                 string
}

type Run struct{ /* … */ }
func (r *Run) Events() iter.Seq[Event]            // replays from the first event (D1062)
func (r *Run) Wait() (*RunResult, error)          // Status, OK, Totals, Diagnostics, Summaries, Conversations

type Event struct {
	Type string                                   // "testFinished", "checkEvaluated", …
	Seq  uint64
	Data json.RawMessage                          // the event as protobuf JSON, as TypeScript's data (D1054)
}
func (e Event) Test() (*TestResult, bool)         // typed readers (D1895); false for other kinds
func (e Event) Summary() (*SummaryResult, bool)
func (e Event) Conversation() (*Conversation, bool)

// PlannedInstance, RunSummary, RunDetail, CheckResult and Exchange are aliases of the generated
// protobuf types, so a caller reads every field the engine gives without importing internal/gen.
// Selection{Select, Tags, Paths, Grep, IncludeSkipped} and Overrides{Profile, Sets} are embedded
// in PlanOptions (with Repeat), RunOptions and CallOptions (with Keep).
// Errors, matched with errors.As / errors.Is:
//   *SidecarError, *VersionMismatchError, *CompileError (Diagnostics at builder sites),
//   *ConnectionLostError, *ProtocolError (an answer that does not read; the sidecar is kept),
//   *EngineError (the JSON-RPC and Connect codes), *OptionError, *BuildError,
//   ErrCancelled (wraps context.Cause(ctx)).
```

### 3.5 An example test file

```go
// services/users/signup_test.go   (file ID users.signup)
package users_test

import (
	"testing"

	"github.com/v007m/vc-rs/sdks/go/vc"
	"github.com/v007m/vc-rs/sdks/go/vctest"
)

var signup = vc.TestFile("Sign-up rules").
	Tags("users").
	Tests(
		vc.Test("createsUsersFromRows", "Creates a user for each row").
			Examples(
				vc.Obj("name", "Ada Lovelace", "email", "ada@example.com"),
				vc.Obj("name", "Grace Hopper", "email", "grace@example.com"),
			).
			Call("users#create").
			Expect(
				vc.Body("name").Equals(vc.Example("name")),
				vc.Body("email").Equals(vc.Example("email")),
			),
		vc.Test("rejectsDuplicateEmail").
			Before(vc.Call("users#create").Vars(vc.Obj("email", "ada@example.com"))).
			Call("users#create").
			Vars(vc.Obj("email", "ada@example.com")).
			Expect(vc.Status(409)),
	)

// Runs every instance of signup as a subtest; `vc build` also looks for this name (Q3).
func TestVibranium(t *testing.T) {
	vctest.Run(t, vctest.Options{Files: []vc.File{signup}})
}

// Your own Go test, reaching the engine as `vc call` does.
func TestFirstUserHasAnEmail(t *testing.T) {
	p := vctest.Project(t, vctest.Options{})
	res, err := p.Call(t.Context(), "users#get", vc.Map{"userId": "1"})
	if err != nil {
		t.Fatal(err)
	}
	if res.Status != 200 {
		t.Fatalf("status %d", res.Status)
	}
}
```

```console
$ go test ./services/users -run 'TestVibranium/users.signup' -v
=== RUN   TestVibranium
=== RUN   TestVibranium/users.signup
=== RUN   TestVibranium/users.signup/createsUsersFromRows_[row_1]
=== PAUSE TestVibranium/users.signup/createsUsersFromRows_[row_1]
…
--- FAIL: TestVibranium (0.52s)
    --- FAIL: TestVibranium/users.signup (0.00s)
        --- PASS: TestVibranium/users.signup/createsUsersFromRows_[row_1] (0.31s)
        --- PASS: TestVibranium/users.signup/createsUsersFromRows_[row_2] (0.31s)
        --- FAIL: TestVibranium/users.signup/rejectsDuplicateEmail (0.40s)
            signup_test.go:0: users.signup#rejectsDuplicateEmail: expect.status: expected 409, got 201 [V5101] (in call users#create)
                  ✕ status: expected 409, got 201 [V5101]
                    --> services/users/signup_test.go:27:11
                exchanges (redacted):
                  POST http://localhost:7421/users → 201
```

## 4. The sidecar client (`internal/rpc`)

It uses the standard library only (`os/exec`, `bufio`, `encoding/json`, `sync`) and follows the behaviour the TypeScript and Python clients already test:

- **Start** (D1058–D1060, D1093): on the first engine call, `exec.Command(bin, "sdk", "serve", ["--profile", p], ["--set", k=v]…)` with `Dir` set to the project root, `Env` from the options, and no shell. `initialize {contractVersion: "1.0.0"}` comes first. A different major is a `*VersionMismatchError` naming both versions (the `data.kind: "contractVersion"` refusal, D1044). A child that dies or breaks the protocol while starting is reported with its exit code and stderr after a 1 s grace. After a failed start, the next call starts a new sidecar.
- **Built in G3.4**: `vc/callbacks.go`. The project serves `callback.invoke` through the rpc client's handlers, which already give the 64-at-once limit, the `$/cancelRequest` context and -32601 for other methods. A failure is a `*CallbackError{Entry, Err, Stack}`: `Stack` is set for a recovered panic, and a result `json.Marshal` refuses (NaN, a channel) fails as "its result is not JSON". `OnCallbackError` gets the `*CallbackError`; vc gets its message. The fake vc's `callback` mode invokes each callback a program's files name and reports the answers.
- **Built in G3.3**: `vc/run.go` and `vc/project_run.go`. `RunOptions` embeds `PlanOptions`; `Seed` is a decimal string, as `vc run --seed` takes it. The run is sent with `rpc.Client.Stream`: ctx governs only the wait for a slot, and once the run is sent the client waits for vc's answer whatever ctx does, so `Wait` never returns while vc still runs it. `Run.Handle` is the `sdk-<n>` handle. An event that cannot be read stops the run with a cancel, and `Wait` gives a `*ProtocolError`. `Failed` with added files is an `*OptionError`, as in TypeScript.
- **Built in G3.2**: `vc/sidecar.go` (start, initialize, close, the stderr tail), `vc/engine.go` (typed engine.v1 calls, results read with protojson, unknown fields ignored), `vc/paths.go` and `vc/binary.go`; `internal/fakevc`'s `Server` is the fake vc, and the `vc` package's `TestMain` runs it when the test binary is started with `FAKE_VC` set, so the sidecar tests start a real child process. The sidecar is started outside the project's lock, once, and every caller waits for that start under its own `ctx`; a failed start is tried again by the next caller, and a start that `Close` overtakes is closed when it ends. Until G7.2 adds the install cache, `VIBRANIUM_BIN` is the only way to name `vc`. Engine errors are `*EngineError` (the JSON-RPC code, and the Connect code for -32000).
- **Pipes**: stdin and stdout carry the protocol. stderr is **piped, never inherited**. A reader keeps its last 64 KiB for error messages. If the child inherited the test binary's stderr, `go test` would wait on that pipe after the test process exits.
- **Framing** (D1047): `Content-Length` frames of at most 16 MiB, header lines of at most 1 KiB, headers of at most 8 KiB, LF or CRLF line endings, unknown headers skipped, the last `Content-Length` wins, and writes end in CRLF. A bad frame fails the connection (D1059). A JSON-RPC error with `id: null` is a `VIBRANIUM_REFUSED` warning, and the connection goes on (D1504).
- **Requests**: one reader goroutine and one writer goroutine, with a pending map from id to channel. A semaphore of 64 slots caps requests in flight; `engine/cancel` and `engine/release` bypass it. A request whose `ctx` ends while it waits for a slot leaves the queue unsent (D1069); one whose `ctx` ends after it was sent returns `ctx.Err()` at once, and its slot stays held until vc answers. A busy reply (-32001) is retried four times, after 25, 50, 100 and 200 ms. Built in G3.1: `internal/rpc` (`framing.go`, `client.go`, `dispatch.go`, `errors.go`), with `internal/fakevc`'s `Peer` as vc's end of an in-process pipe.
- **Runs** (D1062, D1064–D1068): each run sends its own handle `sdk-<n>`. `engine/runEvent` notifications are routed by request `id`, and an unknown event type is dropped (D1054). When `ctx` is cancelled, the client sends `engine/cancel {run, level: STOP}`, and `Wait` returns `ErrCancelled` once vc answers, so the call slot and the program stay held until the run ends. A `not_found` cancel is quiet, and so is a cancel on a closed connection (D1109, D1116). Any other refusal is a `VIBRANIUM_CANCEL` warning. A compile that yields no program is a `*CompileError`. Errors that only checks find go into `RunResult.Diagnostics` (D1064). Handles are released after the run. Only a lost connection retires the sidecar; a `not_found` release is quiet, and any other refusal is a `VIBRANIUM_RELEASE` warning, so one failed release cannot end the runs and callbacks that share the sidecar.
- **Callbacks** (D1072–D1074, D1137): `callback.invoke {id, input}` runs the registered Go function on a goroutine. At most 64 run at once, and the rest queue. Its `ctx` is cancelled on `$/cancelRequest` or when the connection closes. A returned error or a recovered panic is answered as an error (vc cuts it to 4096 characters). The full error and stack go to `OnCallbackError`. A result that is not JSON (`json.Marshal` fails) is an error answer. Any other request from the sidecar gets -32601.
- **Close** (D1067): `Close` closes stdin, waits up to 15 s (vc's 5 s for calls plus up to 10 s for cleanups), then kills the child. If the test binary dies instead (a `go test -timeout` panic, say), stdin hits EOF and vc stops the runs and runs their cleanups on its own.
- **Diagnostics at the call site** (D1053, D1061): the emitted YAML is re-parsed with positions (`internal/yamlin`) to map a line back to the deepest field's `CallSite`. Sites are shown relative to the working directory, and engine locations relative to the project.
- **Security**: there is no socket, so nothing listens and no token exists. The Connect server's loopback and token rules do not come into play. The environment goes to the child whole, as in TypeScript and Python, and is never logged. `--set` values are on the child's command line, as in the other SDKs, so the guide steers secrets to the environment or `.env`. Failure output uses only the engine's redacted exchanges. Callback inputs are never logged.

## 5. `go test` integration (`vctest`)

```go
package vctest

type Options struct {
	Root    string        // default: nearest folder at or above the package dir with vibranium.config.yaml (as D1869)
	Files   []vc.File     // code files to add
	Select  []string      // the CLI's selectors; default: the Files' IDs, or the whole project when Files is empty
	Tags    []string
	Profile []string
	Sets    map[string]string
	Env     []string
	Timeout time.Duration // per instance; default 300 s (pytest's vibranium_timeout, D1123)
}

func Run(t *testing.T, opts Options)
func Project(tb testing.TB, opts Options) *vc.Project // opened, Files added, closed at tb.Cleanup
```

How `Run` works:

1. **One project per call.** It opens a `Project`, adds `Files`, registers `Close` with `t.Cleanup` and plans the selection (`engine/plan` on the compiled handle, D1076). The default `go test ./...` runs each package's test binary on its own, so each `Run` call gets its own sidecar, as each pytest-xdist worker does (D1122). There is no package-level state.
2. **Compile errors** fail `t` once with the diagnostics at the builder calls, and no subtests are created (D1125).
3. **Subtests**: one `t.Run(fileID, …)` per vc test file, and inside it one `t.Run(label, …)` per planned instance. The label is the plan label without `<fileId>#` (D1094, D1121). Go rewrites spaces to `_`, so `readsRows [row 2]` shows as `readsRows_[row_2]`, and the guide shows how to quote it in `-run`. A file with no instances gets one skipped subtest, `has no vc tests` (D1094).
4. **One run per file that honours `-run`**: each instance subtest records that it was selected and calls `t.Parallel()`, which pauses it until its parent's function returns. Go never calls the function of a subtest that `-run` filters out, so after the loop the file subtest knows exactly which instances will run. Before returning, it starts one unrecorded run (`record: false`) of them on a goroutine, selected as the whole file, whole tests or `test:n` (D1097, D1123). The paused subtests then resume and each waits for its own instance's result. A `t.Cleanup` on the file subtest waits for the run's end, so cleanups finish before the test returns.
5. **Outcomes** (D1097, D1124): passed, flaky and allowed failures pass. A skip is `t.Skip` with the reason and the test's line. Failed and blocked are `t.Error` with the failure, each failed check at its builder call or YAML line, the redacted exchanges from `checkEvaluated` and `exchanged` events, and an inline function's error with its stack, without the SDK's own frames.
6. **Timeouts**: each instance waits `Timeout`, capped at `t.Deadline()` minus 5 s. The wait counts from the file run's last result (or its start), not from when the subtest resumed, as pytest's per-item wait does, so instances queued behind slow ones in one run do not time out while they wait their turn. At that point the run is cancelled and the instance fails with a message naming the wait, instead of `go test` panicking. If the panic happens anyway, vc cleans up on stdin EOF (§4).
7. **Go's other flags**: `-count=n` runs the whole test again, with a new run each time. `-failfast`, `-v`, `-json` and `-shuffle` need nothing. `-parallel` does not limit vc's concurrency; the project's `concurrency` does, as with the TypeScript and Python runners. A rerun of one instance is `-run 'TestVibranium/users.crud/listsUsers$'`.
8. **YAML tests** are run by naming them: `vctest.Run(t, vctest.Options{Select: []string{"users.crud"}})`. There is no implicit collection of `*.test.yaml`. A Go package is a directory, and `go test ./...` would otherwise run the same YAML from every package.

**Built in G4.1**: `vctest/options.go`, `run.go`, `filerun.go` and `failure.go`. The file subtest of a file with no instances is itself skipped, `has no vc tests`. `vc.Project.FileIDs(vc.TestKind)` gives the default selection, so api and load files are never selected or made subtests. An instance that times out cancels its file's run, so the file's other waiting instances fail with the same wait message. An inline function's panic shows its stack without the frames in the SDK's own non-test files. Its tests run `TestScenario` in a child test binary (`-test.run`, `-test.v`) with the fake vc's `runner` mode, which plans the program's tests and gives each the outcome its ID names (`Fails`, `Blocked`, `Skips`, `Flaky`, `Allowed`, `Hangs`, `Lost`).

**Built in G4.2**: `vctest/project_test.go` and `gotest_test.go`. The end-to-end tests write a scratch module (the SDK's `go.sum`, a `replace` to the SDK, `GOPROXY=off`, `GOFLAGS=-mod=mod`) and run `go test -json` on it: outcomes, `TestFirstUser` through `vctest.Project`, `-run` with `-count=2`, and `-timeout=8s`, which fails the hanging instance after its cut wait rather than letting go test panic. `-short` skips them.

Its tests re-exec the test binary as the fake `vc` (`internal/fakevc`, chosen by an env var in `TestMain`; stdlib only, the way `os/exec` tests itself). They run real `go test -json` against scratch modules in `t.TempDir()`, with a `replace` pointing at the SDK, so `-run`, `-count`, `-timeout` and skips are checked against the runs they start (the D1108 pattern).

## 6. `vc sdk generate --lang go`

- **Engine**: `SdkLang` gains `Go`. This is the third `match` arm, in both the engine and the CLI, so the project rule applies. A `refactor:` PR first turns the dispatch into a renderer registry: `SdkRenderer { lang, default_out, render(&Shapes) }`, with an entry each for `ts`, `py` and then `go`. `sdk_generate_go.rs` renders from the same `Shapes` (D1118). Auto-detection (`detected()` in `crates/apps/cli/src/sdk_generate.rs`) adds a `go.mod` at the root that requires `github.com/v007m/vc-rs/sdks/go`.
- **Output**: `vcgen/` at the project root, or `--out`. It holds one package per api file, `vcgen/<pkg>/<pkg>.go`, where `<pkg>` is the file ID lower-cased with its dots dropped (`users.admin` → `usersadmin`), plus `vcgen/hooks/hooks.go`. The generated code imports only `github.com/v007m/vc-rs/sdks/go/vc`, so the generator never needs the user's module path. The first line is `// Code generated by vc sdk generate --lang go from <path>; DO NOT EDIT.`, the form `go vet`, gopls and linters treat as generated.
- **Names**: an api's function is its ID in PascalCase, and vars become Go names with initialisms: `userId` → `userID`, `callbackUrl` → `callbackURL`. The project's `…Id`/`…Url` convention makes this common. A Go keyword or predeclared name gets a trailing `_`. A var that is not an identifier is kept only in the YAML key string.
- **Signature**: vars nothing gives a value to are positional, in the D1118 order, so leaving one out is a compile error. The other vars go in a generated `<Api>Vars` struct passed variadically. A nil field is not written, and more than one struct is a `*BuildError` (Q5).

```go
// Code generated by vc sdk generate --lang go from services/users/users.api.yaml; DO NOT EDIT.

package users

import "github.com/v007m/vc-rs/sdks/go/vc"

// CreateVars holds the optional vars of users#create.
type CreateVars struct {
	Name vc.Valueish
}

// Create calls users#create.
func Create(email vc.Valueish, opt ...CreateVars) vc.CallAction { /* vc.APICall("users#create", …) */ }

// Get calls users#get.
func Get(userID vc.Valueish) vc.CallAction { /* vc.APICall("users#get", vc.Obj("userId", userID)) */ }
```

```go
// Code generated by vc sdk generate --lang go; DO NOT EDIT.

package hooks

import "github.com/v007m/vc-rs/sdks/go/vc"

const SeedShop vc.Hook = "/hooks/fixtures.ts#seedShop"
```

Tests: the engine side has unit tests beside `sdk_generate_tests.rs`. The `sdk-go` job runs the real `vc sdk generate --lang go` on the site examples, then `go vet` and the linters over the output (D1134's pattern).

**Built in G5**: the renderer registry was already in place (`RENDERERS` in `sdk_generate.rs` and `SDKS` in the CLI's `sdk_generate.rs`, each path carrying its own folder, so no `default_out` is needed); `SdkLang::Go` adds an entry to each. `crates/engine/src/sdk_generate_go.rs` renders; `go_detect::lists_go_module` is the `go.mod` check, the nearest `go.mod` at or above the root with a `require` line or block entry naming the module exactly, which `vc build` shares. A generated function returns `vc.GeneratedCall(id, len(opt), key, value, ...)`: the pairs keep the D1118 order, a nil value is not written, two structs are a `*BuildError`, and the call site is the generated function's caller, not the generated file. Positional vars share one `vc.Valueish`; a keyword or predeclared name, or `vc`, `o` and `opt`, which the body uses, gets a trailing `_`, and so does a package name that is a keyword, `hooks`, or one the go tool treats specially (`main`, `init`, `internal`, `testdata`, `vendor`). Two api files whose IDs give one package are refused, over every api file of the project whatever the selection, through the registry's `clash` entry (D1911). As D1134 does for Python, the check runs on a committed project, `sdks/go/internal/typed`: its `vcgen/` is what `vc sdk generate --lang go` writes (a `vc-cli` test writes it again and compares, as does `typed_test.go` given `VIBRANIUM_BIN`), its tests use the packages as a project does, and `sdk:go` holds them to gofmt, because golangci-lint skips generated files.

## 7. `vc build` for Go (Q3)

Go cannot load a test file's package-level values at run time the way the Python build imports modules (D1112). The builders live in `_test.go` files, which only `go test` compiles. The Go build reuses that:

- **Detection** (extends D335, D1128): a `go.mod` at the project root or above it that requires `github.com/v007m/vc-rs/sdks/go`; one above it counts only when the root has no `package.json`, `pyproject.toml` or `requirements*.txt` of its own (D1912). The order is Node, then Python, then Go; the worst exit code wins, and a build that exits 130 stops the next (D1128, D1138).
- **Hand-off**: vc runs `go run github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build build [--portable]` in the root, with no shell. `go` comes from `PATH`, as `node` does (D1079), and `go run` uses the module version the project's own `go.mod` requires, so only the project's SDK runs (D335). The child gets the run's environment snapshot with `VIBRANIUM_BIN` set to vc's own path.
- **The entry**: it checks `.vibranium`, `.vibranium/build` and `go/` as D1115 and D1139 do, clears `.vibranium/build/go/`, then lists the packages that declare a `TestVibranium…` function (none: 0 files, exit 0) and runs `go test -count=1 -vet=off -run '^TestVibranium'` on those only, with `VIBRANIUM_BUILD=<status dir>`; a `go test` failure fails the build only when a listed package wrote no status (D1909). In build mode each `vctest.Run` exports instead of running: `engine/export`, then the files plus `<file>.map.json` (D1081), plus a status line. Runner-only tests are listed (D1075, D1105), and the subtests are skipped. The entry folds the statuses into vc's codes: 0 built, 1 runner-only under `--portable`, 2 a compile error, a package that does not build, or two files with one path.
- **Frozen values** (D341): Go has no call hook, so the entry scans the `_test.go` files that call `vc.TestFile`/`APIFile`/`LoadFile` with `go/parser`. It warns at each call of `time.Now`, `math/rand{,/v2}`, `crypto/rand` and `uuid.New*`, with the same text as D1103.
- **Engine**: `.vibranium/build/go/` joins `BUILD_ROOTS` (D1891), so `vc run`, the TUI and the web UI read it, and source-map notes work (D1129, D1132). The help for V5122 names the Go SDK.

The cost is a naming convention: only test functions whose name starts with `TestVibranium` are build entries. Other `vctest.Run` calls still work under `go test`.

**Built in G7.1**: `vc build`'s SDKs are now a registry (`SDK_BUILDS` in `build.rs`: whether the project lists the SDK, and its build), and `go_detect::lists_go_module` finds the nearest `go.mod` at or above the root, one above counting only for a root with no other manifest (D1912). `go run` exits 1 whatever code its program ends with, so `cmd/vibranium-build` ends stdout with `vibranium-build: exit <n>`, which `vc build` reads (D1909). A vendored module must list the entry as a `tool`, which `go mod vendor` then vendors; without it `vc build` refuses before starting `go` (D1909). In build mode `vctest.Run` exports, writes each file and its map through `Project.SourceMap` (the lines of the Go file that added it), records `internal/buildstatus` JSON, and skips; a build path outside `.vibranium/build/go/` is refused. The scan warns only in `_test.go` files that import `vc`, skips `vendor`, `testdata` and dot folders, and gives the file and line of each call. `cmd/vibranium-build`'s tests run the entry with `go run` on a scratch module, with the test binary as a fake vc.

## 8. Packaging, versioning and finding `vc`

- **Module**: `github.com/v007m/vc-rs/sdks/go`. The repository is public, so `go get github.com/v007m/vc-rs/sdks/go@master` works as soon as the module merges. **A tag publishes it**: there is no registry step, and pkg.go.dev picks it up on first fetch. The guide's "not published yet" note therefore says "until the first `sdks/go/v…` tag".
- **Versions** (D1133's rule): the SDK version is the workspace version, and the tag is `sdks/go/vX.Y.Z` on the same commit as `vX.Y.Z`. Go needs the directory prefix for a module in a subfolder. The source carries no version string. The SDK reads its own version from `debug.ReadBuildInfo()` when it needs one (the installer and the cache path). While the version is v0 the path has no `/vN` suffix; a v2 of the SDK would need `sdks/go/v2`. Who pushes the tag is Q4.
- **Module hygiene**: tests that read outside the module (`site/src/examples`, `schema/`) `t.Skip` when those paths are missing, so a user's `go test all` never fails on them. Testdata stays small, because the module zip holds everything under `sdks/go`.
- **Finding `vc`** (D334, D1082, D1093 for Go): `VIBRANIUM_BIN`, else `<os.UserCacheDir()>/vibranium/vc/<sdk version>/<target>/vc[.exe]`, else a `*SidecarError` naming both and the install command. It never looks on `PATH`, and the SDK never downloads anything during a test.
- **Installer** (Q2): `go run github.com/v007m/vc-rs/sdks/go/cmd/vibranium-install@vX.Y.Z` fetches `vc-cli-<target>.{tar.xz,zip}` for its own version from the GitHub release over HTTPS. It checks the archive against both the release's `.sha256` and `sha256.sum`, extracts only `vc`, and writes it atomically with mode 0755 into a 0700 cache folder, refusing links. It prints the path, so CI can cache that folder. Targets follow the release archives: macOS arm64 and x64, Linux gnu and musl for x64 and arm64, and Windows x64 and arm64.

**Built in G7.2** (D1910): the installer is a module of its own, `sdks/go/cmd/vibranium-install` (go 1.27.3), so sigstore-go's tree never joins a project's module graph through the SDK, whose `internal/deps` allow list is unchanged; its `deps_test.go` allows only `sigstore-go`, `ulikunitz/xz` and `golang/snappy` (already in sigstore-go's graph) as direct requirements. Besides both checksums, it fetches the archive's attestations from `api.github.com/repos/v007m/vc-rs/attestations/sha256:<digest>` (an entry with no inline bundle is read from its `bundle_url` over HTTPS, without the token, and snappy-decoded, as `gh attestation` does) and installs only when one verifies with sigstore-go against Sigstore's public-good root (TUF, cached in `<cache>/vibranium/sigstore-tuf`): SLSA provenance whose subjects include the archive's file name with that digest (one run attests every target's archives, so the digest alone would let another target's archive pass), with a signed certificate timestamp and a Rekor entry, whose certificate names the issuer `https://token.actions.githubusercontent.com`, the SAN and build config `https://github.com/v007m/vc-rs/.github/workflows/release.yml@refs/tags/<its version>`, the source repository `https://github.com/v007m/vc-rs` at that tag, and a GitHub-hosted runner. An offline test checks v0.4.1's real attestation, and that another tag or digest is refused. Linux gets the musl archive; `vc.binary` looks in the same `<UserCacheDir>/vibranium/vc/<version>/<target>/` when `VIBRANIUM_BIN` is not set and the SDK's version (from `debug.ReadBuildInfo`) is a release. `publish-go-module.yml`, a dist publish job run after `host` (D1913), pushes both module tags with `GITHUB_TOKEN`; like the other publish jobs it skips prereleases.

## 9. Docs

- `site/src/content/docs/guides/go-sdk.mdx` (sidebar order after Python), with the same sections as the Python guide: Set up, Write a test, Apis and load files, Typed apis, Inline functions, Summaries, Tool loops, Run it with `go test`, Build for `vc run`, Errors point at your code, Drive the engine, Related.
- Its examples are checked (D339, the memory's "site examples must check"). `docs_test.go` extracts each `go` block titled `….go` and its `yaml` block into a scratch module, runs it, and compares the emitted YAML, as `test_docs.py` does. Blocks titled `vcgen/…` are written beside them.
- Built in G6.2: `site/src/content/docs/guides/go-sdk.mdx` (sidebar order 13) has every section but Build for `vc run`, which G7.1 adds with `vc build`; `sdks/go/internal/docs/docs_test.go` writes each titled `go` block into a scratch module, `example.com/shop`, at its title, adds beside each example one `TestDocsEmit<n>` that builds the block's one top-level var, and runs `go test -run '^TestDocsEmit' ./...` there, so every titled block also compiles; an untitled block must parse, as a file or as a function body. The CLI reference (`reference/cli/sdk.mdx`) and the guides index name Go.
- Updates in the same PRs: `reference/cli/sdk` (`--lang go`, `vcgen/`), `reference/cli/build` (the Go hand-off), the install page (the Go installer), `guides/index.mdx`, the LLD's SDKs section (phase 7: Go built), `cli-workflow.md`, and the PRD's R27/R28.

## 10. CI

An `sdk-go` job in `ci.yml`, beside `sdk-python`. It runs on `ubuntu-latest` and only when the existing `sdk` path filter matches (`sdks/**`, `proto/**`, `mise.toml`, workflows), so a PR that does not touch the SDKs spends no minutes on it:

```
mise-action (go, buf, protoc-gen-go, golangci-lint)   # pinned in mise.toml; golangci-lint from its GitHub release
golangci-lint run ./...          # gofmt/goimports, govet, staticcheck (ST1003 naming), errcheck,
                                 # gosec, revive (doc comments), funlen 40, gocognit 10: the Rust limits
go test -race ./...
go mod tidy -diff
buf generate ../../proto --template buf.gen.yaml    # then internal/gen must match the index: proto staleness (D1055)
go test ./internal/deps          # inside go test ./...: go list -m all ⊆ the reviewed allow list (GATE-JSLICENSE's role for Go)
govulncheck ./...                # go run …/govulncheck@v1.11.0, pinned in the task
GOOS=windows go vet ./...        # Windows paths and vc.exe, without a Windows runner
```

- The same steps are a `mise run sdk:go` task, so they run on a local machine or the Linux VPS, not only on GitHub's minutes.
- The **contract suite** (D339, D1131) gains a Go leg in the `gates` job's existing `sdk-contract` step, where vc is already built. `sdks/contract/go.mod` (with `replace` to `../go`), `scenarios/<name>/scenario.go` (one small package per scenario, beside `scenario.ts` and `scenario.py`) and `go/run/main.go <scenarioDir> <projectRoot> <outDir>`. `test_contract.py` runs the Go leg when `VIBRANIUM_GO` names a `go`. Go must report what YAML reports, and the same places as the other code legs. Built in G6.1: as Go cannot load a package at run time, `go/run/main.go` imports each scenario package and picks it by its folder's name; each exports `Files []scenario.File{Builder, Source}` (`go/scenario`), with `services/…/<name>.vc.go` sources, so the overlays land where Python's and TypeScript's do. `test_contract.py` runs `go -C sdks/contract run ./go/run …` and checks that every scenario has a Go side; the places are compared with Python's. `mise run sdk:go` lints the contract module with the SDK's `.golangci.yml` and checks its tidiness.
- The SDK must write the site examples byte for byte (`vc/golden_test.go`, as `test_golden.py`; `signup.test.yaml` is compared as a tree, in `vc/fromyaml_test.go`). It must also cover every schema key in both directions (`vc/coverage_test.go`, with its tables in `coverage_*_test.go`, as D1090 and `test_schema_coverage.py` do).
- Release packaging is unaffected: there are no Go artifacts to build, and the only release step is the tag (Q4).

## 11. Milestone plan

Hand-written lines only; generated `internal/gen` code is not counted. Each step is one commit sized as a ≤ ~400-line PR, with tests first. They land in three PRs, G0–G1, G2–G4 and G5–G7 (Q6).

| # | PR | Lines (est.) |
| --- | --- | --- |
| G0.1 | `refactor(engine)`: `vc sdk generate` renderers as a registry (no behaviour change) | ~150 |
| G0.2 | `feat(engine)`: `.vibranium/build/go/` in `BUILD_ROOTS`, overlays, discovery and source-map notes; V2001 across ts/py/go; `mise run public-api`; D1045/D1129 docs | ~200 |
| G1 | `build(sdk-go)`: module, `go.mod`, mise pins (go, golangci-lint, protoc-gen-go), `buf.gen.yaml`, `.golangci.yml`, deps allow-list test, `sdk-go` job, `mise run sdk:go` | ~250 |
| G2.1 | builders core: immutable fields, call sites, `Obj`/`Map`, `BuildError`, values, templates and `Fake` | ~400 |
| G2.2 | `internal/yamlout`: the house-style emitter, byte-identical to TS and Python, with golden tests on their fixtures | ~400 |
| G2.3 | matchers and checks | ~400 |
| G2.4 | test file, test, actions, lifecycle, request | ~400 |
| G2.5 | api file and api (http, graphql, grpc, sse, websocket), load file | ~400 |
| G2.6 | scores, summary, matrix, loop, tools, simulated user, plugin score and format | ~400 |
| G2.7 | schema coverage and site-example golden tests | ~300 |
| G2.8 | `internal/yamlin`, `FromYAML`, the source map | ~350 |
| G3.1 | framing, JSON-RPC client, the fake vc | ~400 |
| G3.2 | sidecar start and close, binary discovery, `Project` (Add, Check, Plan, Export, Files, Call, ListRuns, GetRun), diagnostics at sites | ~400 |
| G3.3 | `Run`, events, `Wait`, ctx cancel, results and warnings | ~400 |
| G3.4 | tier-3 callbacks (`Fn`, `Custom`, `Func`, `callback.invoke`, `$/cancelRequest`) | ~350 |
| G4.1 | `vctest.Run`: root, plan, subtests, the `t.Parallel` run-per-file, outcomes, failure text | ~400 |
| G4.2 | `vctest.Project`, timeouts and deadline, `go test -json` e2e tests | ~300 |
| G5 | `vc sdk generate --lang go` (Rust renderer, CLI, detection) and the generated-fixture lint in `sdk-go` | ~400 |
| G6.1 | contract suite Go leg | ~350 |
| G6.2 | `guides/go-sdk.mdx`, `docs_test.go`, reference and design-doc updates | ~400 |
| G7.1 | `vc build` for Go: detection in `build_detect.rs`, `cmd/vibranium-build`, build mode in `vctest`, frozen-value scan (Q3) | ~400 |
| G7.2 | `cmd/vibranium-install`, the cache lookup, and the release job that pushes the `sdks/go/v…` tag (Q2, Q4) | ~350 |

G0 and G1 unblock everything. G2.x and G3.1 can run in parallel lanes once G2.1 lands. G4 needs G3. G5 needs G0.1 and G2.4. G7 comes last and can slip to the next milestone without holding back the rest (Q3).

## 12. Decisions

The decisions are Round 181 (D1886–D1904) in `decision-log.md`: the module's shape (D1886), its two runtime dependencies (D1887), builder names and misuse (D1888, D1889), call sites (D1890), `.vibranium/build/go/` (D1891), the sidecar client (D1892), finding and installing `vc` (D1893, D1894), the run API and inline functions (D1895, D1896), `vctest` (D1897–D1899), `vc sdk generate --lang go` (D1900), `vc build` for Go (D1901), module versions (D1902), the quality gates (D1903), and the docs and how the steps land (D1904).

## 13. Questions, as decided

Sarath took every recommendation on 1 January 2027.

| # | Question | Options | Decided |
| --- | --- | --- | --- |
| Q1 | The YAML reader for `FromYAML` and the source map | (a) `go.yaml.in/yaml/v3`, the YAML org's maintained continuation of `gopkg.in/yaml.v3`, whose node API has lines and columns; (b) stdlib only: drop `FromYAML` from Go, and build the source map while emitting, which departs from D1053 | **(a)**: parity with TS and Python, at two dependencies as they have |
| Q2 | How a Go project gets `vc` | (a) `VIBRANIUM_BIN`, then a cache filled by an explicit `vibranium-install`; (b) `VIBRANIUM_BIN` only; (c) download automatically on first use. Side question: the macOS and Linux archives are `.tar.xz`, which the standard library cannot read, so (a) needs `github.com/ulikunitz/xz` (pure Go, BSD-3, imported only by `cmd/vibranium-install`), or dist's `unix-archive = ".tar.gz"` (changes every release asset), or the system `tar` | **(a) with `ulikunitz/xz` confined to the installer**: a version-matched binary as the other SDKs give, no hidden network in tests, and release assets untouched |
| Q3 | `vc build` for Go in 0.5 | (a) build it now as in §7, with the `TestVibranium*` name convention; (b) defer to the next milestone, in which case Go tests run only under `go test` and not in `vc run` or the UIs | **(a)**, as the last PR group (G7.1), so the three SDKs stay equal (D335). It can slip on its own without holding back the rest |
| Q4 | Who pushes `sdks/go/vX.Y.Z` | (a) a dist post-announce job in `release.yml` with `contents: write` (GITHUB_TOKEN, no new secret); (b) `hub release ship` pushes both tags (an agent-hub change); (c) by hand, as brew and npm are today (D1130) | **(a)**: no secret, no human step, and tracked projects never tag by hand |
| Q5 | Typed api signatures | (a) required vars positional, optional ones in a variadic `<Api>Vars` struct; (b) one struct with every var, where the compiler does not catch a missing required var | **(a)**: the compiler catches a missing var, as mypy does for Python's keyword-only vars |
| Q6 | How the 22 steps land | (a) one PR each, each under 400 lines (CLAUDE.md); (b) commits on one session branch, merged in three PRs (G0–G1, G2–G4, G5–G7), as the #100 and eval tracks were | **(b)** given the scarce Actions minutes, with each commit still under ~400 lines and reviewed as a unit |
