package vc

import (
	"runtime"
	"strings"
	"testing"
)

// listUsers stands in for a function `vc sdk generate --lang go` writes.
func listUsers(userID Valueish, opt ...struct{ Limit Valueish }) CallAction {
	var o struct{ Limit Valueish }
	if len(opt) > 0 {
		o = opt[0]
	}
	return GeneratedCall("users#list", len(opt), "limit", o.Limit, "userId", userID)
}

func TestAGeneratedCallWritesItsVarsInOrderAndLeavesOutTheNilOnes(t *testing.T) {
	wantPlain(t, listUsers(V("userId"), struct{ Limit Valueish }{Limit: 10}), `{call: "users#list", vars: {limit: 10, userId: "${var.userId}"}}`)
	wantPlain(t, listUsers("u1"), `{call: "users#list", vars: {userId: "u1"}}`)
	wantPlain(t, GeneratedCall("orders#list", 0), `{call: "orders#list"}`)
}

func TestAGeneratedCallIsSitedWhereTheGeneratedFunctionWasCalled(t *testing.T) {
	_, _, line, _ := runtime.Caller(0)
	_, sites := built(t, Map{"step": listUsers("u1")})
	site, ok := sites.Nearest("step")
	if !ok || !strings.HasSuffix(site.File, "generated_test.go") || site.Line != line+1 {
		t.Errorf("site %+v, want generated_test.go:%d", site, line+1)
	}
}

func TestAGeneratedCallGivenTwoVarsStructsIsABuildErrorAtItsCaller(t *testing.T) {
	_, _, line, _ := runtime.Caller(0)
	err := buildErr(t, Map{"step": listUsers("u1", struct{ Limit Valueish }{}, struct{ Limit Valueish }{})})
	if !strings.Contains(err.Message, "users#list takes at most one optional-vars struct, got 2") || err.Path != "step.vars" {
		t.Errorf("got %q at %q", err.Message, err.Path)
	}
	if err.Site.Line != line+1 {
		t.Errorf("site %+v, want line %d", err.Site, line+1)
	}
}
