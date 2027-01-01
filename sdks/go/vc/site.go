package vc

import (
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
)

// sdkPackages is the import path prefix of this module's packages, whose frames are never a call
// site (D1890).
const sdkPackages = "github.com/v007m/vc-rs/sdks/go/"

// deepest is how many frames a call site is looked for in.
const deepest = 64

// CallSite is a place in the user's code where a builder was called. Line counts from 1; Go
// gives no column, so Column is 0 unless a source map names one.
type CallSite struct {
	File   string
	Line   int
	Column int
}

// known reports whether the site names a place.
func (s CallSite) known() bool {
	return s.File != ""
}

// captureSite is the first frame on the stack outside this module's packages; the module's own
// tests count as outside, as a user's code would.
func captureSite() CallSite {
	return outsideSDK(1)
}

// generatedSite is the caller of the function `vc sdk generate --lang go` wrote that called
// GeneratedCall, which calls this: the place in the user's code, not the generated file (D1900).
func generatedSite() CallSite {
	return outsideSDK(3)
}

// outsideSDK is the first frame outside this module's packages past the skip frames above its
// caller.
func outsideSDK(skip int) CallSite {
	pcs := make([]uintptr, deepest)
	frames := runtime.CallersFrames(pcs[:runtime.Callers(2, pcs)])
	for {
		frame, more := frames.Next()
		if skip == 0 && !inSDK(frame) {
			return CallSite{File: frame.File, Line: frame.Line}
		}
		skip = max(skip-1, 0)
		if !more {
			return CallSite{}
		}
	}
}

func inSDK(frame runtime.Frame) bool {
	return strings.HasPrefix(frame.Function, sdkPackages) && !strings.HasSuffix(frame.File, "_test.go")
}

// FormatSite is `file:line`, or `file:line:column` when the column is known, with the file
// relative to root when it lies inside it (D1061).
func FormatSite(site CallSite, root string) string {
	if !site.known() {
		return "<unknown>"
	}
	file := site.File
	if root != "" {
		if rel, err := filepath.Rel(root, file); err == nil && filepath.IsLocal(rel) {
			file = filepath.ToSlash(rel)
		}
	}
	text := file + ":" + strconv.Itoa(site.Line)
	if site.Column > 0 {
		text += ":" + strconv.Itoa(site.Column)
	}
	return text
}
