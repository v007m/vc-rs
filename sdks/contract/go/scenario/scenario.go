// Package scenario is what each contract scenario's scenario.go gives the Go side (D339).
package scenario

import "github.com/v007m/vc-rs/sdks/go/vc"

// File is one file builder and the source path it is added at, as scenario.py's pairs are.
type File struct {
	Builder vc.File
	Source  string
}
