package vc

import (
	"errors"
	"path/filepath"
	"strings"
	"testing"
)

func TestProjectPathsAreSlashedAndInsideTheRoot(t *testing.T) {
	root := t.TempDir()
	cases := map[string]string{
		"services/users/crud_test.go":                     "services/users/crud_test.go",
		`services\users\crud_test.go`:                     "services/users/crud_test.go",
		"./services/../services/a.go":                     "services/a.go",
		filepath.Join(root, "services", "b", "b_test.go"): "services/b/b_test.go",
	}
	for path, want := range cases {
		if got, err := projectPath(root, path); err != nil || got != want {
			t.Errorf("%s: %q %v", path, got, err)
		}
	}
	for _, path := range []string{"..", "../x.go", ".", "", filepath.Dir(root), "C:/x.go", "//host/x.go"} {
		if got, err := projectPath(root, path); err == nil || !strings.Contains(err.Error(), "not inside the project") {
			t.Errorf("%q gave %q", path, got)
		}
	}
}

func TestOverlayPathsMirrorTheGoFile(t *testing.T) {
	cases := []struct {
		source string
		kind   FileKind
		want   string
	}{
		{"services/users/signup_test.go", TestKind, ".vibranium/build/go/services/users/signup.test.yaml"},
		{"services/users/users.go", APIKind, ".vibranium/build/go/services/users/users.api.yaml"},
		{"services/users/crud.vc_test.go", TestKind, ".vibranium/build/go/services/users/crud.test.yaml"},
		{"load/peak_test.go", LoadKind, ".vibranium/build/go/load/peak.load.yaml"},
		{"_test.go", TestKind, ".vibranium/build/go/_test.test.yaml"},
		{"main.go", TestKind, ".vibranium/build/go/main.test.yaml"},
	}
	for _, c := range cases {
		if got, err := overlayPath(c.source, c.kind); err != nil || got != c.want {
			t.Errorf("%s: %q %v", c.source, got, err)
		}
	}
	if _, err := overlayPath("services/users/crud.py", TestKind); err == nil || !strings.Contains(err.Error(), "not a Go file") {
		t.Errorf("a Python file: %v", err)
	}
}

func TestFileIDsComeFromTheOverlayPath(t *testing.T) {
	cases := map[string]string{
		".vibranium/build/go/services/users/signup.test.yaml":             "users.signup",
		".vibranium/build/go/services/users/users.api.yaml":               "users",
		".vibranium/build/go/services/payments/refunds/partial.test.yaml": "payments.refunds.partial",
		".vibranium/build/go/load/peak.load.yaml":                         "peak",
		"services/users/crud.test.json":                                   "users.crud",
	}
	for path, want := range cases {
		kind := FileKind(strings.Split(filepath.Base(path), ".")[1])
		if got := fileID(path, kind); got != want {
			t.Errorf("%s: %q, want %q", path, got, want)
		}
	}
}

func TestTheBinaryComesFromVIBRANIUM_BINAndNeverFromPATH(t *testing.T) {
	if got, err := vcBinary([]string{"VIBRANIUM_BIN=/a/vc", "PATH=/bin", "VIBRANIUM_BIN=/b/vc"}); err != nil || got != "/b/vc" {
		t.Errorf("got %q %v", got, err)
	}
	_, err := vcBinary([]string{"PATH=/usr/local/bin", "VIBRANIUM_BIN="})
	var sidecar *SidecarError
	if !errors.As(err, &sidecar) || !strings.Contains(err.Error(), "never looks on PATH") {
		t.Errorf("got %v", err)
	}
}

func TestEngineErrorsReadAsThePackagesErrors(t *testing.T) {
	mismatch := &VersionMismatchError{SDK: "1.0.0"}
	var sidecar *SidecarError
	if !errors.As(mismatch, &sidecar) || !strings.Contains(mismatch.Error(), "engine contract (none)") {
		t.Errorf("got %v", mismatch)
	}
	if got := (&EngineError{Code: -32001, Message: "busy"}).Error(); got != "busy (-32001)" {
		t.Errorf("got %q", got)
	}
	if got := (&OptionError{Option: "failed", Message: "no"}).Error(); got != "failed: no" {
		t.Errorf("got %q", got)
	}
}
