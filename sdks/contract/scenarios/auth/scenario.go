// Package auth is the auth scenario's Go side.
package auth

import (
	"github.com/v007m/vc-rs/sdks/contract/go/scenario"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// Files are the scenario's files.
var Files = []scenario.File{{
	Builder: vc.TestFile("Auth flow").Tags("auth").Tests(
		vc.Test("sendsBearerToken", "Sends the token the login flow saved").Call("echo#whoAmI").
			Expect(vc.Status(200), vc.CEL("sends the bearer token", "response.body.headers.authorization == 'Bearer token-for-ada'")),
		vc.Test("logsInAsAnotherUser", "Uses the same flow with other vars").Call("echo#whoAmI").
			AuthWith("demoLogin", vc.Obj("username", "grace")).
			Expect(vc.CEL("logs in as grace", "response.body.headers.authorization == 'Bearer token-for-grace'")),
	),
	Source: "services/echo/auth.vc.go",
}}
