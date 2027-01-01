package vc

import (
	"path/filepath"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/gen/resultsv1"
)

func TestDiagnosticsFormatAsVcCheckDoes(t *testing.T) {
	root := t.TempDir()
	site := CallSite{File: filepath.Join(root, "a_test.go"), Line: 4}
	cases := map[string]Diagnostic{
		"warning[V4001]: w\n  --> a_test.go:4": {Code: "V4001", Severity: SeverityWarning, Message: "w", Site: &site},
		"info[V1]: i\n  --> x.yaml:1:2\n   = label": {Code: "V1", Severity: SeverityInfo, Message: "i", At: &Location{File: "x.yaml", Line: 1, Column: 2},
			Secondary: []Label{{Text: "label"}}},
		"error[V2]: e": {Code: "V2", Severity: SeverityError, Message: "e"},
	}
	for want, d := range cases {
		if got := d.Format(root); got != want {
			t.Errorf("got %q, want %q", got, want)
		}
	}
	two := &CompileError{Diagnostics: []Diagnostic{cases["error[V2]: e"], cases["error[V2]: e"], cases["warning[V4001]: w\n  --> a_test.go:4"]}}
	if got := two.Error(); got != "the project has 2 errors:\nerror[V2]: e\n\nerror[V2]: e" {
		t.Errorf("got %q", got)
	}
}

func TestAnUnknownSeverityIsAnErrorAndSpansStartAtOne(t *testing.T) {
	found := mapDiagnostics([]*enginev1.Diagnostic{{Code: "V9", Severity: enginev1.Severity(42),
		Primary: &enginev1.Label{Span: &resultsv1.Span{File: "f.yaml"}}}}, nil)
	if d := found[0]; d.Severity != SeverityError || d.At.Line != 1 || d.At.Column != 1 || d.Site != nil {
		t.Errorf("got %+v %+v", d, d.At)
	}
}
