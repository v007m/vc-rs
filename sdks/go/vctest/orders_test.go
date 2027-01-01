package vctest

import "github.com/v007m/vc-rs/sdks/go/vc"

// orders hangs until the run is cancelled, then has an instance vc never finishes.
var orders = vc.TestFile("Orders").Tests(vc.Test("itHangs").Call("a"), vc.Test("getsLost").Call("a"))
