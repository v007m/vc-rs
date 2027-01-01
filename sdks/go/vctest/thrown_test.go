package vctest

import (
	"errors"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/vc"
)

func TestACallbackFailureIsReportedOnceWithTheTestThatRaisedIt(t *testing.T) {
	opts := Options{Root: here(t), Env: fakeEnv(t, "serve")}
	s := &session{opts: opts, p: Project(t, opts)}
	site := vc.CallSite{File: here(t) + "/users_test.go", Line: 3}
	one := &vc.CallbackError{Entry: vc.CallbackEntry{ID: "cb1", Site: site}, Err: errors.New("no shop")}
	two := &vc.CallbackError{Entry: vc.CallbackEntry{ID: "cb2", Site: site}, Err: errors.New("")}
	s.thrown(one, one.Entry)
	s.thrown(two, two.Entry)
	if got := s.thrownFor("1 check failed"); len(got) != 0 {
		t.Errorf("a test no callback failed in: %v", got)
	}
	if got := strings.Join(s.thrownFor(two.Error()), "\n"); !strings.Contains(got, "inline function cb2") || strings.Contains(got, "cb1") {
		t.Errorf("cb2's test: %q", got)
	}
	if got := s.thrownFor(two.Error()); len(got) != 0 {
		t.Errorf("reported twice: %v", got)
	}
	if got := strings.Join(s.thrownFor("hook failed: "+one.Error()), "\n"); !strings.Contains(got, "inline function cb1 (users_test.go:3): no shop") {
		t.Errorf("cb1's test: %q", got)
	}
}
