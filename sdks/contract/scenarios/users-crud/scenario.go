// Package userscrud is the users-crud scenario's Go side.
package userscrud

import (
	"github.com/v007m/vc-rs/sdks/contract/go/scenario"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// Files are the scenario's files.
var Files = []scenario.File{{
	Builder: vc.TestFile("User accounts").Tags("users", "smoke").
		BeforeAll(vc.Command("vc demo start --port 7421 --detach")).
		AfterAll(vc.Command("vc demo stop --port 7421")).
		Tests(
			vc.Test("listsUsers", "Lists users").Call("users#list").Expect(vc.Status(200)),
			vc.Test("createsUser", "Creates a user with the given email").Call("users#create").
				Vars(vc.Obj("email", "ada@example.com")).
				Expect(vc.Body("email").Equals("ada@example.com"), vc.Body("id").Type("string")),
			vc.Test("getsCreatedUser", "Returns the user that was just created").
				Before(vc.Call("users#create")).Call("users#get").
				Expect(vc.Status(200), vc.Body("id").Equals(vc.V("userId")), vc.Timing("total").Lt("500ms")),
			vc.Test("rejectsMissingEmail", "Rejects a user without an email").Call("users#create").
				Body(vc.Obj("name", "No Email")).Expect(vc.Status(400)),
		),
	Source: "services/users/crud.vc.go",
}}
