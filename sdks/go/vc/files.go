package vc

import "github.com/v007m/vc-rs/sdks/go/internal/yamlout"

// FileKind is a definition file's kind: "test", "api" or "load".
type FileKind string

// The kinds of definition file.
const (
	TestKind FileKind = "test"
	APIKind  FileKind = "api"
	LoadKind FileKind = "load"
)

// File is a file builder: a TestFileBuilder, APIFileBuilder or LoadFileBuilder. A file has no
// `id`: its path gives it (D921).
type File interface {
	buildable
	// Kind is the file's kind.
	Kind() FileKind
	// Build is the file's tree with the call site of each node, or the first *BuildError.
	Build() (BuiltFile, error)
	origin() CallSite
}

// BuiltFile is a built file: its tree and the call site of each node.
type BuiltFile struct {
	Kind  FileKind
	Tree  yamlout.Map
	Sites *SiteMap
}

// YAML is the file's text in the house style (D1057).
func (b BuiltFile) YAML() (string, error) {
	return yamlout.Emit(b.Tree)
}

// build is f's tree, its inline functions named by namer.
func build(f File, namer callbackNamer) (BuiltFile, error) {
	sites := newSiteMap()
	tree, err := f.vcBuild(buildCtx{sites: sites, namer: namer})
	if err != nil {
		return BuiltFile{}, err
	}
	m, _ := tree.(yamlout.Map)
	return BuiltFile{Kind: f.Kind(), Tree: m, Sites: sites}, nil
}

// fileKeys are the keys every definition file has.
type fileKeys[B any] struct {
	base[B]
	kind FileKind
}

// Kind is the file's kind.
func (f fileKeys[B]) Kind() FileKind { return f.kind }

// Name is the file's free-text name.
func (f fileKeys[B]) Name(name string) B { return f.set("name", name, replaceIt) }

// varsFile adds the keys a test file and an api file share: vars and their per-profile
// overrides.
type varsFile[B any] struct {
	fileKeys[B]
}

// Vars merges the file's vars into the earlier ones.
func (f varsFile[B]) Vars(vars Valueish) B { return f.set("vars", vars, mergeIt) }

// Profiles adds per-profile overrides of the file's vars: Obj("profile", "staging", "vars", …).
func (f varsFile[B]) Profiles(profiles ...Valueish) B { return f.set("profiles", profiles, appendIt) }

func startFile(name string) node {
	if name == "" {
		return newNode(defaultLead)
	}
	return newNode(defaultLead, entry{key: "name", value: name})
}

// TestFileBuilder is a *.test.yaml file.
type TestFileBuilder struct {
	varsFile[TestFileBuilder]
}

func testFileOf(n node) TestFileBuilder {
	return TestFileBuilder{varsFile[TestFileBuilder]{fileKeys[TestFileBuilder]{base: base[TestFileBuilder]{n: n, make: testFileOf}, kind: TestKind}}}
}

// TestFile is a test file, named name unless it is empty. Its source is the Go file that calls
// this, such as services/users/signup_test.go (file ID users.signup).
func TestFile(name string) TestFileBuilder { return testFileOf(startFile(name)) }

// Build is the file's tree with the call site of each node, or the first *BuildError.
func (f TestFileBuilder) Build() (BuiltFile, error) { return build(f, newCallbackRegistry()) }

// Tags adds tags to every test; later calls add more.
func (f TestFileBuilder) Tags(tags ...string) TestFileBuilder {
	return f.set("tags", listOf(tags), appendIt)
}

// BeforeAll adds actions run once before the file's first test.
func (f TestFileBuilder) BeforeAll(actions ...Action) TestFileBuilder {
	return f.set("beforeAll", actionList(actions), appendIt)
}

// AfterAll adds actions run once after the file's last test.
func (f TestFileBuilder) AfterAll(actions ...Action) TestFileBuilder {
	return f.set("afterAll", actionList(actions), appendIt)
}

// BeforeEach adds actions run before each test.
func (f TestFileBuilder) BeforeEach(actions ...Action) TestFileBuilder {
	return f.set("beforeEach", actionList(actions), appendIt)
}

// AfterEach adds actions run after each test.
func (f TestFileBuilder) AfterEach(actions ...Action) TestFileBuilder {
	return f.set("afterEach", actionList(actions), appendIt)
}

// Tests adds the file's tests; later calls add more.
func (f TestFileBuilder) Tests(tests ...TestBuilder) TestFileBuilder {
	return f.set("tests", listOf(tests), appendIt)
}

// Skip skips every test of the file, with a reason, until a date when one is given.
func (f TestFileBuilder) Skip(reason string, until ...string) TestFileBuilder {
	return f.set("skip", reasonUntil(reason, until), replaceIt)
}

// AllowFailure runs the file's tests, but their failures do not fail the run.
func (f TestFileBuilder) AllowFailure(reason string, until ...string) TestFileBuilder {
	return f.set("allowFailure", reasonUntil(reason, until), replaceIt)
}
