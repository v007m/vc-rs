package vc

import "testing"

func TestActionsWriteTheirLeadKeyFirst(t *testing.T) {
	wantPlain(t, Call("users#create").Vars(Obj("email", "a@b.c")).ID("make"), `{id: "make", call: "users#create", vars: {email: "a@b.c"}}`)
	wantPlain(t, Reuse("shared.flows#logsIn").Save(Map{"token": V("t")}), `{test: "shared.flows#logsIn", save: {token: "${var.t}"}}`)
	wantPlain(t, Command("make seed"), `{command: "make seed"}`)
	wantPlain(t, Command("make", CommandOptions{Env: Map{"A": "1"}}), `{command: {run: "make", env: {A: "1"}}}`)
	wantPlain(t, APICall("users#list", Obj()), `{call: "users#list"}`)
}

func TestRequestKeysMergeAndReplace(t *testing.T) {
	c := Call("a").Headers(Map{"x": "1"}).Headers(Obj("y", "2")).Body("one").Body("two").
		Expect(Status(200)).Expect(Header("x").Exists()).Tools(Map{"lookup": "ok"}).
		Loop(LoopOptions{Max: 4, Until: []Check{Status(200)}}).Auth("admin")
	wantPlain(t, c, `{call: "a", headers: {x: "1", y: "2"}, body: "two", `+
		`expect: {status: 200, headers: {x: {$exists: true}}}, tools: {lookup: "ok"}, `+
		`loop: {max: 4, until: {status: 200}}, auth: "admin"}`)
	wantPlain(t, Call("a").Loop(LoopOptions{}).Retry(3), `{call: "a", loop: {}, retry: 3}`)
}
