// Package polling is the polling scenario's Go side.
package polling

import (
	"github.com/v007m/vc-rs/sdks/contract/go/scenario"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// Files are the scenario's files.
var Files = []scenario.File{{
	Builder: vc.TestFile("Waiting for a user").Tags("users").Tests(
		vc.Test("waitsForNewUser", "Polls until the new user can be read").
			Before(vc.Call("users#create")).Call("users#get").
			Poll(vc.Polling{Until: []vc.Check{vc.Status(200), vc.Body("id").Equals(vc.V("userId"))}, Every: "500ms", Timeout: "10s"}).
			Expect(vc.Status(200)),
	),
	Source: "services/users/polling.vc.go",
}}
