// Package signupexamples is the signup-examples scenario's Go side.
package signupexamples

import (
	"github.com/v007m/vc-rs/sdks/contract/go/scenario"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// Files are the scenario's files.
var Files = []scenario.File{{
	Builder: vc.TestFile("Sign-up rules").Tags("users").Tests(
		vc.Test("createsUsersFromRows", "Creates a user for each row").
			Examples(
				vc.Obj("name", "Ada Lovelace", "email", "ada@example.com"),
				vc.Obj("name", "Grace Hopper", "email", "grace@example.com"),
				vc.Obj("name", "Alan Turing", "email", "alan@example.com"),
			).
			Call("users#create").
			Expect(vc.Body("name").Equals(vc.Example("name")), vc.Body("email").Equals(vc.Example("email"))),
		vc.Test("rejectsBadBodies", "Rejects bodies without a valid email").
			Examples(vc.Obj("body", vc.Obj("name", "No Email")), vc.Obj("body", vc.Obj("name", "Number Email", "email", 42))).
			Call("users#create").
			Body(vc.Example("body")).
			Expect(vc.Status(400), vc.Body("error").Contains("email")),
	),
	Source: "services/users/signup.vc.go",
}}
