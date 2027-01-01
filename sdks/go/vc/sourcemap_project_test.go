package vc

import (
	"encoding/json"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

func TestSourceMapMapsAnAddedFilesLinesToItsGoFile(t *testing.T) {
	_, here, line, _ := runtime.Caller(0)
	file := TestFile("Mapped").Tests(Test("listsUsers").Call("users#list").Expect(Status(200)))
	p, err := Open(ProjectOptions{Root: filepath.Dir(here)})
	if err != nil {
		t.Fatal(err)
	}
	if err = p.Add(file); err != nil {
		t.Fatal(err)
	}
	path := buildRoot + "sourcemap_project.test.yaml"
	text := p.Files()[path]
	mapped, ok, err := p.SourceMap(path, text)
	var decoded struct {
		Source string   `json:"source"`
		Lines  [][3]int `json:"lines"`
	}
	if err != nil || !ok || json.Unmarshal([]byte(mapped), &decoded) != nil {
		t.Fatalf("map %q %v %v", mapped, ok, err)
	}
	if decoded.Source != "sourcemap_project_test.go" || len(decoded.Lines) == 0 || decoded.Lines[0][1] != line+1 {
		t.Errorf("map %s, want lines at %d of sourcemap_project_test.go in\n%s", mapped, line+1, text)
	}
	if _, ok, _ := p.SourceMap("other.test.yaml", text); ok {
		t.Error("a path with no added file has a map")
	}
	if _, _, err := p.SourceMap(path, "a: [\n"); err == nil || !strings.Contains(err.Error(), path) {
		t.Errorf("bad YAML gave %v", err)
	}
}
