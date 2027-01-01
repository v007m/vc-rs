package vctest

import "github.com/v007m/vc-rs/sdks/go/vc"

// queued takes 1.6 s in all, one instance after another: more than one instance's 1 s wait.
var queued = vc.TestFile("Queued").Tests(vc.Test("isSlowA").Call("a"), vc.Test("isSlowB").Call("a"),
	vc.Test("isSlowC").Call("a"), vc.Test("isSlowD").Call("a"))
