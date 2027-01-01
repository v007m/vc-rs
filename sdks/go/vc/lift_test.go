package vc

import "testing"

func TestACallActionsKeysMergeIntoTheTestsAsTheirSettersDo(t *testing.T) {
	test := Test("t").Expect(Status(201)).Vars(Obj("a", 1)).Headers(Map{"x": "1"}).
		Call(Call("users#create").Expect(Header("etag").Exists()).Vars(Obj("b", 2)).Headers(Map{"y": "2"}))
	wantYAML(t, TestFile("").Tests(test), "tests:\n  - id: t\n    expect:\n      status: 201\n      headers:\n        etag:\n          $exists: true\n"+
		"    vars:\n      a: 1\n      b: 2\n    headers:\n      x: \"1\"\n      y: \"2\"\n    call: users#create\n")
}
