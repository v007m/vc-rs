package vctest

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/vc"
)

// key is a test instance as vc's results name it: the test ID, its example row (-1 for none)
// and its repeat.
type key struct {
	test   string
	row    int
	repeat int
}

// instance is one planned vc test instance, one subtest.
type instance struct {
	name    string
	test    string
	ordinal int
	key     key
}

// file is one vc test file's instances, in plan order.
type file struct {
	id        string
	instances []instance
}

// Run runs the project's tests as subtests of t: one per vc test file, then one per test
// instance, named by its label less `<fileId>#`. The instances -run keeps of each file start
// together in one unrecorded run. A compile error fails t once, with the diagnostics at their
// builder calls.
func Run(t *testing.T, opts Options) {
	t.Helper()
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
		sel = s.p.FileIDs()
	}
	plan, err := s.p.Plan(ctx, vc.PlanOptions{Selection: vc.Selection{Select: sel, Tags: s.opts.Tags}})
	if err != nil {
		return nil, err
	}
	files := grouped(plan.Planned)
	for _, id := range s.p.FileIDs() {
		if !slices.ContainsFunc(files, func(f file) bool { return f.id == id }) && (len(s.opts.Select) == 0 || slices.Contains(s.opts.Select, id)) {
			files = append(files, file{id: id})
		}
	}
	return files, nil
}

func grouped(planned []*vc.PlannedInstance) []file {
	var files []file
	seen := map[string]int{}
	for _, item := range planned {
		owner, _, _ := strings.Cut(item.GetTest(), "#")
		if len(files) == 0 || files[len(files)-1].id != owner {
			files = append(files, file{id: owner})
		}
		seen[item.GetTest()]++
		row := -1
		if item.ExampleRow != nil {
			row = int(item.GetExampleRow())
		}
		inst := instance{name: strings.TrimPrefix(item.GetLabel(), owner+"#"), test: item.GetTest(), ordinal: seen[item.GetTest()],
			key: key{test: item.GetTest(), row: row, repeat: int(item.GetRepeatIndex())}}
		files[len(files)-1].instances = append(files[len(files)-1].instances, inst)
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

// selectors are the selection for chosen: the whole file, whole tests, or instances (`test:n`).
func selectors(f file, chosen map[key]bool) []string {
	if len(chosen) == len(f.instances) {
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
	if len(some) == every {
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
