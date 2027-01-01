package vctest

import "github.com/v007m/vc-rs/sdks/go/vc"

// empty has no tests, and broken does not compile.
var (
	empty  = vc.TestFile("Empty")
	broken = vc.TestFile("Broken").Tests(vc.Test("callsNothing").Call("BROKEN"))
)
