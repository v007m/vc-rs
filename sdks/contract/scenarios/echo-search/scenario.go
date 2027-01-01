// Package echosearch is the echo-search scenario's Go side.
package echosearch

import (
	"github.com/v007m/vc-rs/sdks/contract/go/scenario"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// Files are the scenario's files.
var Files = []scenario.File{{
	Builder: vc.TestFile("Search").Tags("search").Tests(
		vc.Test("echoesSearchTerm", "Sends each term as a query parameter").
			Examples(vc.Obj("term", "shoes", "limit", 5), vc.Obj("term", "red hats", "limit", 20)).
			Call("echo#search").
			Expect(vc.Body("query").Equals(vc.Obj("q", vc.Example("term"), "limit", vc.Example("limit").Pipe("string")))),
	),
	Source: "services/echo/search.vc.go",
}}
