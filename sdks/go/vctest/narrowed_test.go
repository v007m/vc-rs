package vctest

import (
	"slices"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/vc"
)

// runSelection is what the file run of a Run with opts would select, with every planned
// instance of its first file chosen.
func runSelection(t *testing.T, opts Options) []string {
	t.Helper()
	opts.Root, opts.Env, opts.Files = here(t), fakeEnv(t, "runner"), []vc.File{users}
	p := Project(t, opts)
	s := &session{opts: opts, p: p}
	files, err := s.plan(t.Context())
	if err != nil || len(files) == 0 {
		t.Fatalf("plan: %v %v", files, err)
	}
	all := map[key]bool{}
	for _, inst := range files[0].instances {
		all[inst.key] = true
	}
	return selectors(files[0], all)
}

func TestANarrowedPlanRunsOnlyWhatItPlanned(t *testing.T) {
	if got := runSelection(t, Options{}); !slices.Equal(got, []string{"users"}) {
		t.Errorf("the whole file: %v", got)
	}
	if got := runSelection(t, Options{Select: []string{"users#rowsPass:2"}}); !slices.Equal(got, []string{"users#rowsPass:2"}) {
		t.Errorf("one instance: %v", got)
	}
	if got := runSelection(t, Options{Select: []string{"users#passes"}}); !slices.Equal(got, []string{"users#passes:1"}) {
		t.Errorf("one test: %v", got)
	}
	if got := runSelection(t, Options{Tags: []string{"smoke"}}); slices.Contains(got, "users") {
		t.Errorf("tags: %v", got)
	}
}

func TestAnInterleavedPlanGroupsEachFileOnce(t *testing.T) {
	files := grouped(planned("a#x", "b#y", "a#z"))
	if len(files) != 2 || files[0].id != "a" || len(files[0].instances) != 2 || files[1].id != "b" {
		t.Errorf("got %+v", files)
	}
}

func TestOnlyAddedTestFilesAreSelectedAndMadeSubtests(t *testing.T) {
	opts := Options{Root: here(t), Env: fakeEnv(t, "runner"), Files: []vc.File{users, vc.APIFile("Shop")}}
	s := &session{opts: opts, p: Project(t, opts)}
	files, err := s.plan(t.Context())
	if err != nil || len(files) != 1 || files[0].id != "users" {
		t.Errorf("got %+v %v", files, err)
	}
}
