package vctest

import (
	"context"

	"github.com/v007m/vc-rs/sdks/go/vc"
)

// users is the scenarios' main file: an outcome per test, as the fake vc's runner mode gives it.
var users = vc.TestFile("Users").Tests(
	vc.Test("passes").Call("a"),
	vc.Test("rowsPass").Examples(vc.Obj("n", 1), vc.Obj("n", 2)).Call("a"),
	vc.Test("itFails").Call("a"),
	vc.Test("getsBlocked").Call("a"),
	vc.Test("itSkips").Call("a"),
	vc.Test("isFlaky").Call("a"),
	vc.Test("isAllowed").Call("a"),
	vc.Test("crossesModels").Matrix(vc.Obj("model", []string{"a", "b"})).Call("a"),
	vc.Test("panics").Before(vc.Fn(func(context.Context, vc.Input) (any, error) { panic("no shop") })).Call("a"),
)
