package deps_test

import (
	"os/exec"
	"slices"
	"strings"
	"testing"
)

// allowed is every module the build graph may hold besides this one, each with why it is there
// and its licence. A new module is added here only once it has been reviewed (D1887).
var allowed = map[string]string{
	"google.golang.org/protobuf": "runtime: the engine.v1 types and protojson (D1887); BSD-3-Clause",
	"go.yaml.in/yaml/v3":         "runtime: FromYAML and the source map, internal/yamlin only (D1887, Q1); MIT and Apache-2.0",
	"github.com/google/go-cmp":   "graph only: required by google.golang.org/protobuf's tests; BSD-3-Clause",
	"github.com/golang/protobuf": "graph only: required by google.golang.org/protobuf's go.mod; BSD-3-Clause",
}

// graph is `go list -m all` without the main module.
func graph(t *testing.T) []string {
	t.Helper()
	if _, err := exec.LookPath("go"); err != nil {
		t.Skip("no go on PATH")
	}
	out, err := exec.CommandContext(t.Context(), "go", "list", "-m", "-f", "{{if not .Main}}{{.Path}}{{end}}", "all").Output()
	if err != nil {
		t.Fatalf("go list -m all: %v", err)
	}
	return strings.Fields(string(out))
}

func TestTheModuleGraphHoldsOnlyReviewedModules(t *testing.T) {
	found := graph(t)
	for _, path := range found {
		if _, ok := allowed[path]; !ok {
			t.Errorf("%s is not on the reviewed allow list in internal/deps; review it, then add it", path)
		}
	}
	for path := range allowed {
		if !slices.Contains(found, path) {
			t.Errorf("%s is on the allow list but no longer in the graph; take it off", path)
		}
	}
}
