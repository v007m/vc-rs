package vctest

import (
	"fmt"
	"path/filepath"
	"regexp"
	"runtime"
	"slices"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/resultsv1"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// report is the instance's outcome as go test shows it (D1097, D1124): passed, flaky and
// allowed failures pass; a skip is t.Skip with its reason; failed and blocked are t.Error.
func (s *session) report(t *testing.T, inst instance, o outcome) {
	t.Helper()
	if o.test == nil {
		t.Error(inst.test + ": " + o.why)
		return
	}
	switch o.test.GetStatus() {
	case resultsv1.TestStatus_TEST_STATUS_PASSED, resultsv1.TestStatus_TEST_STATUS_ALLOWED_FAILURE:
	case resultsv1.TestStatus_TEST_STATUS_FLAKY:
		t.Logf("%s is flaky: it failed, then passed on a retry", inst.test)
	case resultsv1.TestStatus_TEST_STATUS_SKIPPED:
		t.Skip(s.skipText(inst, o.test))
	default:
		t.Error(s.failureText(o.test))
	}
}

func (s *session) skipText(inst instance, test *resultsv1.Test) string {
	text := inst.test + ": skipped"
	if test.SkipReason != nil {
		text += ": " + test.GetSkipReason()
	}
	if at, ok := s.testSite(inst.test); ok {
		text += " (" + vc.FormatSite(at, s.p.Root()) + ")"
	}
	return text
}

// testSite is the builder call behind a test's `id:` in an added file, asked at the column of
// `id:`, where the test's mapping starts.
func (s *session) testSite(test string) (vc.CallSite, bool) {
	owner, id, _ := strings.Cut(test, "#")
	line := regexp.MustCompile(`^\s*(?:-\s+)?id:\s*['"]?` + regexp.QuoteMeta(id) + `['"]?\s*$`)
	for path, text := range s.p.Files() {
		if !strings.HasSuffix(strings.TrimSuffix(path, ".test.yaml"), strings.ReplaceAll(owner, ".", "/")) {
			continue
		}
		for n, l := range strings.Split(text, "\n") {
			if line.MatchString(l) {
				return s.p.SiteOf(path, n+1, strings.Index(l, "id:")+1)
			}
		}
	}
	return vc.CallSite{}, false
}

// failureText is why test failed or was blocked, each failed check at its builder call, then
// the exchanges vc gave, which it redacted (D338), then the failures of inline functions.
func (s *session) failureText(test *resultsv1.Test) string {
	lines := []string{test.GetLabel() + ": " + headline(test)}
	for _, check := range test.GetChecks() {
		if !check.GetPassed() {
			lines = append(lines, s.checkLines(check)...)
		}
	}
	if len(test.GetExchanges()) > 0 {
		lines = append(lines, "", "exchanges (redacted):")
	}
	for _, x := range test.GetExchanges() {
		lines = append(lines, exchangeLines(x)...)
	}
	return strings.Join(append(lines, s.thrownFor(test.GetFailure().GetMessage())...), "\n")
}

func headline(test *resultsv1.Test) string {
	failure := test.GetFailure()
	text := orText(failure.GetMessage(), "failed")
	if failure != nil && failure.Code != nil {
		text += " [" + failure.GetCode() + "]"
	}
	if test.BlockedBy != nil {
		text = "blocked by " + test.GetBlockedBy()
	}
	if failure != nil && failure.Action != nil {
		text += " (in " + failure.GetAction() + ")"
	}
	return text
}

func (s *session) checkLines(check *resultsv1.Check) []string {
	what := strings.ToLower(strings.TrimPrefix(check.GetKind().String(), "CHECK_KIND_"))
	if check.Target != nil {
		what += " " + check.GetTarget()
	}
	got := "expected " + orText(check.GetExpected(), "?") + ", got " + orText(check.GetActual(), "nothing")
	if check.Error != nil {
		got = check.GetError()
	}
	if check.Code != nil {
		got += " [" + check.GetCode() + "]"
	}
	lines := []string{"  ✕ " + what + ": " + got}
	if check.Diff != nil {
		for _, l := range strings.Split(check.GetDiff(), "\n") {
			lines = append(lines, "      "+l)
		}
	}
	if at := s.place(check.GetSpan()); at != "" {
		lines = append(lines, "    --> "+at)
	}
	return lines
}

func orText(text, otherwise string) string {
	if text == "" {
		return otherwise
	}
	return text
}

// place is where a span lies: its builder call in an added file, else the file's line.
func (s *session) place(span *resultsv1.Span) string {
	if span.GetFile() == "" {
		return ""
	}
	line, column := max(int(span.GetStartLine()), 1), max(int(span.GetStartColumn()), 1)
	if site, ok := s.p.SiteOf(span.GetFile(), line, column); ok {
		return vc.FormatSite(site, s.p.Root())
	}
	return fmt.Sprintf("%s:%d:%d", span.GetFile(), line, column)
}

func exchangeLines(x *resultsv1.Exchange) []string {
	status := "no response"
	if x.Status != nil {
		status = fmt.Sprint(x.GetStatus())
	}
	lines := []string{fmt.Sprintf("  %s %s → %s", x.GetMethod(), x.GetUrl(), status)}
	for _, h := range x.GetRequestHeaders() {
		lines = append(lines, "    > "+h.GetName()+": "+h.GetValue())
	}
	if len(x.GetRequestBody()) > 0 {
		lines = append(lines, "    > "+strings.ToValidUTF8(string(x.GetRequestBody()), "�"))
	}
	for _, h := range x.GetResponseHeaders() {
		lines = append(lines, "    < "+h.GetName()+": "+h.GetValue())
	}
	if body := x.GetResponseBody(); len(body) > 0 {
		cut := map[bool]string{true: " …"}[x.GetBodyTruncated()]
		lines = append(lines, "    < "+strings.ToValidUTF8(string(body), "�")+cut)
	}
	return lines
}

// thrownFor is the inline function's failure the test's failure names, with its stack less the
// SDK's frames. vc's message holds the whole *CallbackError text, which names the callback's ID,
// so each failure goes with the test that raised it, and is given once.
func (s *session) thrownFor(message string) []string {
	s.mu.Lock()
	defer s.mu.Unlock()
	for i, failed := range s.failed {
		if !strings.Contains(message, failed.Error()) {
			continue
		}
		s.failed = slices.Delete(s.failed, i, i+1)
		lines := []string{"", fmt.Sprintf("inline function %s (%s): %v", failed.Entry.ID, vc.FormatSite(failed.Entry.Site, s.p.Root()), failed.Err)}
		if failed.Stack != nil {
			lines = append(lines, userStack(failed.Stack))
		}
		return lines
	}
	return nil
}

// sdkFolder is the SDK module's folder, whose frames a stack leaves out.
var sdkFolder = func() string {
	_, file, _, _ := runtime.Caller(0)
	return filepath.Dir(filepath.Dir(file)) + string(filepath.Separator)
}()

// userStack is a goroutine stack less the frames in the SDK's own files (its tests' are kept).
func userStack(stack []byte) string {
	lines := strings.Split(strings.TrimRight(string(stack), "\n"), "\n")
	out := lines[:1]
	for i := 1; i+1 < len(lines); i += 2 {
		file := strings.TrimSpace(lines[i+1])
		sdk := strings.HasPrefix(file, sdkFolder) && !strings.Contains(file, "_test.go:")
		if sdk || strings.Contains(file, "/runtime/debug/") {
			continue
		}
		out = append(out, lines[i], lines[i+1])
	}
	return strings.Join(out, "\n")
}
