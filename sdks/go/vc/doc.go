// Package vc writes Vibranium tests, apis and load files in Go. Its builders write the same tree a
// *.test.yaml, *.api.yaml or *.load.yaml file holds, and a Project sends that tree to a
// `vc sdk serve` sidecar, which compiles, plans and runs it exactly as it runs YAML (D334, D335).
//
// Builders are immutable values: every method returns a new builder and leaves its receiver as
// it was. A value of the wrong kind never panics; it is recorded at the builder call and returned
// as a *BuildError when the file is built (D1889).
package vc
