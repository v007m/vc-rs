package vc

import (
	"fmt"
	"os"
	"strings"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
)

// Severity is how bad a diagnostic is: "error", "warning" or "info".
type Severity string

// The severities.
const (
	SeverityError   Severity = "error"
	SeverityWarning Severity = "warning"
	SeverityInfo    Severity = "info"
)

var severities = map[enginev1.Severity]Severity{
	enginev1.Severity_SEVERITY_ERROR: SeverityError, enginev1.Severity_SEVERITY_WARNING: SeverityWarning,
	enginev1.Severity_SEVERITY_INFO: SeverityInfo,
}

// Location is a place in a file the engine compiled, 1-based.
type Location struct {
	File   string
	Line   int
	Column int
}

// TextEdit is one change to a file's text, by byte offsets, in the file the engine compiled.
type TextEdit struct {
	File    string
	Start   int
	End     int
	NewText string
}

// Fix is a change that resolves a diagnostic; Certain ones are safe to apply without asking.
type Fix struct {
	Title   string
	Certain bool
	Edits   []TextEdit
}

// Label is a note on a place the diagnostic involves, with the builder call behind it when the
// place is in a file a builder wrote.
type Label struct {
	Text string
	At   *Location
	Site *CallSite
}

// Diagnostic is a compiler diagnostic with the code, help and fixes `vc check` gives. At is where
// the engine reported it; Site is the builder call that wrote the node At points to.
type Diagnostic struct {
	Code      string
	Severity  Severity
	Message   string
	At        *Location
	Site      *CallSite
	Text      string
	Secondary []Label
	Notes     []string
	Help      []string
	Fixes     []Fix
}

func label(l *enginev1.Label, maps map[string]sourceMap) Label {
	span := l.GetSpan()
	if span.GetFile() == "" {
		return Label{Text: l.GetText()}
	}
	at := &Location{File: span.GetFile(), Line: max(int(span.GetStartLine()), 1), Column: max(int(span.GetStartColumn()), 1)}
	out := Label{Text: l.GetText(), At: at}
	if m, ok := maps[at.File]; ok {
		if site, found := m.siteAt(at.Line, at.Column); found {
			out.Site = &site
		}
	}
	return out
}

// mapDiagnostics are the engine's diagnostics, mapped back to the builder calls that wrote their
// nodes (D1061).
func mapDiagnostics(found []*enginev1.Diagnostic, maps map[string]sourceMap) []Diagnostic {
	out := make([]Diagnostic, len(found))
	for i, d := range found {
		primary := label(d.GetPrimary(), maps)
		severity, ok := severities[d.GetSeverity()]
		if !ok {
			severity = SeverityError
		}
		out[i] = Diagnostic{Code: d.GetCode(), Severity: severity, Message: d.GetMessage(), At: primary.At,
			Site: primary.Site, Text: primary.Text, Notes: d.GetNotes(), Help: d.GetHelp()}
		for _, l := range d.GetSecondary() {
			out[i].Secondary = append(out[i].Secondary, label(l, maps))
		}
		for _, f := range d.GetFixes() {
			out[i].Fixes = append(out[i].Fixes, fixOf(f))
		}
	}
	return out
}

func fixOf(f *enginev1.Fix) Fix {
	out := Fix{Title: f.GetTitle(), Certain: f.GetCertain()}
	for _, e := range f.GetEdits() {
		out.Edits = append(out.Edits, TextEdit{File: e.GetFile(), Start: int(e.GetStart()), End: int(e.GetEnd()), NewText: e.GetNewText()})
	}
	return out
}

// place is `file:line:column`, the file relative to start when it lies under it.
func place(l Location, start string) string {
	return FormatSite(CallSite(l), start)
}

// Format is `vc check`'s layout: the code and message, where, then its labels, notes, help and
// fixes. Paths are relative to start when under it, the working directory when start is "".
func (d Diagnostic) Format(start string) string {
	if start == "" {
		start, _ = os.Getwd()
	}
	lines := []string{fmt.Sprintf("%s[%s]: %s", d.Severity, d.Code, d.Message)}
	switch {
	case d.Site != nil && d.At != nil:
		lines = append(lines, "  --> "+FormatSite(*d.Site, start), "  (in "+place(*d.At, start)+")")
	case d.Site != nil:
		lines = append(lines, "  --> "+FormatSite(*d.Site, start))
	case d.At != nil:
		lines = append(lines, "  --> "+place(*d.At, start))
	}
	if d.Text != "" {
		lines = append(lines, "   = "+d.Text)
	}
	for _, l := range d.Secondary {
		lines = append(lines, "   = "+labelWhere(l, start)+l.Text)
	}
	lines = appendPrefixed(lines, "   = note: ", d.Notes)
	lines = appendPrefixed(lines, "   = help: ", d.Help)
	for _, f := range d.Fixes {
		lines = append(lines, "   = fix: "+f.Title)
	}
	return strings.Join(lines, "\n")
}

func labelWhere(l Label, start string) string {
	switch {
	case l.Site != nil:
		return FormatSite(*l.Site, start) + ": "
	case l.At != nil:
		return place(*l.At, start) + ": "
	}
	return ""
}

func appendPrefixed(lines []string, prefix string, items []string) []string {
	for _, item := range items {
		lines = append(lines, prefix+item)
	}
	return lines
}

// CompileError is a compile with errors: the program was not built.
type CompileError struct {
	Diagnostics []Diagnostic
}

func (e *CompileError) Error() string {
	var parts []string
	for _, d := range e.Diagnostics {
		if d.Severity == SeverityError {
			parts = append(parts, d.Format(""))
		}
	}
	plural := "s"
	if len(parts) == 1 {
		plural = ""
	}
	return fmt.Sprintf("the project has %d error%s:\n%s", len(parts), plural, strings.Join(parts, "\n\n"))
}
