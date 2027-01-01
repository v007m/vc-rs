package vc

import "testing"

func TestPollLeavesOutItsZeroFields(t *testing.T) {
	wantYAML(t, TestFile("").Tests(Test("t").Call("a").Poll(Polling{Timeout: "5s"})),
		"tests:\n  - id: t\n    call: a\n    poll:\n      timeout: 5s\n")
	wantYAML(t, TestFile("").Tests(Test("t").Call("a").Poll(Polling{Until: []Check{Status(200)}, Every: "1s"})),
		"tests:\n  - id: t\n    call: a\n    poll:\n      until:\n        status: 200\n      every: 1s\n")
}
