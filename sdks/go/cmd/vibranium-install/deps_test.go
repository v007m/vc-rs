package main

import (
	"os/exec"
	"slices"
	"strings"
	"testing"
)

// direct is every module this installer requires itself, each with why; the rest of the graph is
// theirs. A new one is added only once it has been reviewed (D1894, D1910).
var direct = map[string]string{
	"github.com/sigstore/sigstore-go": "verifies the release archive's build attestation (D1910); Apache-2.0",
	"github.com/ulikunitz/xz":         "reads the .tar.xz release archives (D1894); BSD-3-Clause",
	"github.com/golang/snappy":        "reads a bundle the attestations API stores at its bundle_url, as gh does; already in sigstore-go's graph; BSD-3-Clause",
}

func TestTheInstallerRequiresOnlyReviewedModules(t *testing.T) {
	if _, err := exec.LookPath("go"); err != nil {
		t.Skip("no go on PATH")
	}
	out, err := exec.CommandContext(t.Context(), "go", "list", "-m", "-f", "{{if not (or .Main .Indirect)}}{{.Path}}{{end}}", "all").Output()
	if err != nil {
		t.Fatalf("go list -m all: %v", err)
	}
	found := strings.Fields(string(out))
	for _, path := range found {
		if _, ok := direct[path]; !ok {
			t.Errorf("%s is not on the reviewed list in deps_test.go; review it, then add it", path)
		}
	}
	for path := range direct {
		if !slices.Contains(found, path) {
			t.Errorf("%s is on the list but no longer required; take it off", path)
		}
	}
}
