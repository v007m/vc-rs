package vctest

import (
	"context"
	"errors"
	"fmt"
	"os"
	"slices"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/buildstatus"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// key is a test instance as vc's results name it: the test ID, its example row and matrix cell
// (-1 for none) and its repeat.
type key struct {
	test   string
	row    int
	cell   int
	repeat int
}

// keyOf is the key of a test instance's parts, as a plan or a result gives them.
func keyOf(test string, row, cell *uint32, repeat uint32) key {
	k := key{test: test, row: -1, cell: -1, repeat: int(repeat)}
	if row != nil {
		k.row = int(*row)
	}
	if cell != nil {
		k.cell = int(*cell)
	}
	return k
}

// instance is one planned vc test instance, one subtest.
type instance struct {
	name    string
	test    string
	ordinal int
	key     key
}

// file is one vc test file's instances, in plan order. A narrowed file's plan was cut by
// Select or Tags, so its run names each instance rather than the file or its tests.
type file struct {
	id        string
	instances []instance
	narrowed  bool
}

// Run runs the project's tests as subtests of t: one per vc test file, then one per test
// instance, named by its label less `<fileId>#`. The instances -run keeps of each file start
// together in one unrecorded run. A compile error fails t once, with the diagnostics at their
// builder calls. Under `vc build`, which sets VIBRANIUM_BUILD, Run writes the Files' YAML under
// .vibranium/build/go/ instead, and skips t.
func Run(t *testing.T, opts Options) {
	t.Helper()
	if dir := os.Getenv(buildstatus.Env); dir != "" {
		build(t, opts, dir)
		return
	}
	s := &session{opts: opts}
	p, err := open(opts, s.thrown)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = p.Close() })
	s.p = p
	files, err := s.plan(t.Context())
	if err != nil {
		t.Fatal(failedPlan(p.Root(), err))
	}
	for _, f := range files {
		t.Run(f.id, func(ft *testing.T) { s.runFile(ft, f) })
	}
}

func failedPlan(root string, err error) string {
	var compile *vc.CompileError
	if !errors.As(err, &compile) {
		return err.Error()
	}
	var lines []string
	for _, d := range compile.Diagnostics {
		if d.Severity == vc.SeverityError {
			lines = append(lines, d.Format(root))
		}
	}
	return strings.Join(append(lines, "error: the tests do not compile"), "\n\n")
}

// plan groups the selection's planned instances by file, and adds each added file that has none.
func (s *session) plan(ctx context.Context) ([]file, error) {
	sel := s.opts.Select
	if len(sel) == 0 {
		sel = s.p.FileIDs(vc.TestKind)
	}
	plan, err := s.p.Plan(ctx, vc.PlanOptions{Selection: vc.Selection{Select: sel, Tags: s.opts.Tags}})
	if err != nil {
		return nil, err
	}
	files := grouped(plan.Planned)
	if len(s.opts.Select) > 0 || len(s.opts.Tags) > 0 {
		if err := s.numberInstances(ctx, files); err != nil {
			return nil, err
		}
	}
	return s.withEmpty(files), nil
}

// withEmpty adds each selected added file the plan has no instances of.
func (s *session) withEmpty(files []file) []file {
	for _, id := range s.p.FileIDs(vc.TestKind) {
		planned := slices.ContainsFunc(files, func(f file) bool { return f.id == id })
		if !planned && (len(s.opts.Select) == 0 || slices.Contains(s.opts.Select, id)) {
			files = append(files, file{id: id})
		}
	}
	return files
}

// numberInstances gives a narrowed plan's instances their ordinals in their whole tests, as
// `test:n` counts them (D140), from a plan of their files alone.
func (s *session) numberInstances(ctx context.Context, files []file) error {
	owners := make([]string, len(files))
	for i, f := range files {
		owners[i] = f.id
	}
	if len(owners) == 0 {
		return nil
	}
	whole, err := s.p.Plan(ctx, vc.PlanOptions{Selection: vc.Selection{Select: owners}})
	if err != nil {
		return err
	}
	ordinals := map[key]int{}
	for _, f := range grouped(whole.Planned) {
		for _, inst := range f.instances {
			ordinals[inst.key] = inst.ordinal
		}
	}
	for i := range files {
		files[i].narrowed = true
		renumber(files[i].instances, ordinals)
	}
	return nil
}

func renumber(instances []instance, ordinals map[key]int) {
	for i := range instances {
		if n, ok := ordinals[instances[i].key]; ok {
			instances[i].ordinal = n
		}
	}
}

// grouped are the planned instances by file, in the order each file first appears.
func grouped(planned []*vc.PlannedInstance) []file {
	var files []file
	seen, at := map[string]int{}, map[string]int{}
	for _, item := range planned {
		owner, _, _ := strings.Cut(item.GetTest(), "#")
		index, known := at[owner]
		if !known {
			index, at[owner] = len(files), len(files)
			files = append(files, file{id: owner})
		}
		seen[item.GetTest()]++
		inst := instance{name: strings.TrimPrefix(item.GetLabel(), owner+"#"), test: item.GetTest(), ordinal: seen[item.GetTest()],
			key: keyOf(item.GetTest(), item.ExampleRow, item.Cell, item.GetRepeatIndex())}
		files[index].instances = append(files[index].instances, inst)
	}
	return files
}

// runFile makes a subtest per instance. Each marks itself chosen and pauses in t.Parallel until
// this function returns, so the run started at its end holds exactly the instances -run kept.
func (s *session) runFile(t *testing.T, f file) {
	if len(f.instances) == 0 {
		t.Skip("has no vc tests")
	}
	fr := newFileRun(s, f)
	for _, inst := range f.instances {
		t.Run(inst.name, func(it *testing.T) {
			fr.choose(inst)
			it.Parallel()
			s.report(it, inst, fr.settle(inst, s.opts.wait(it)))
		})
	}
	fr.start()
	t.Cleanup(fr.wait)
}

// selectors are the selection for chosen: the whole file, whole tests, or instances (`test:n`);
// only instances when Select or Tags narrowed the plan.
func selectors(f file, chosen map[key]bool) []string {
	if !f.narrowed && len(chosen) == len(f.instances) {
		return []string{f.id}
	}
	var out []string
	for _, test := range tests(f) {
		out = append(out, testSelectors(f, test, chosen)...)
	}
	return out
}

// testSelectors are the test's chosen instances, or the test itself when all are chosen.
func testSelectors(f file, test string, chosen map[key]bool) []string {
	var some []string
	every := 0
	for _, inst := range f.instances {
		if inst.test != test {
			continue
		}
		every++
		if chosen[inst.key] {
			some = append(some, fmt.Sprintf("%s:%d", test, inst.ordinal))
		}
	}
	if !f.narrowed && len(some) == every {
		return []string{test}
	}
	return some
}

func tests(f file) []string {
	var out []string
	for _, inst := range f.instances {
		if !slices.Contains(out, inst.test) {
			out = append(out, inst.test)
		}
	}
	return out
}
