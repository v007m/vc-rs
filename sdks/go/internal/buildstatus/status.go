// Package buildstatus is what each vctest.Run in build mode tells cmd/vibranium-build (D1901):
// one JSON file per run in the folder VIBRANIUM_BUILD names.
package buildstatus

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"sort"
)

// Env names the folder the build's status files go in; set, it puts vctest.Run in build mode.
const Env = "VIBRANIUM_BUILD"

// Root is the folder the Go build writes, relative to the project root (D1891).
const Root = ".vibranium/build/go/"

// Status is one vctest.Run's build.
type Status struct {
	// Failed is set when the run's files do not compile or could not be written.
	Failed bool `json:"failed"`
	// Written are the paths written, build files and their maps, relative to the project root.
	Written []string `json:"written"`
	// RunnerOnly is how many tests or files were left out, as only the test runner runs them.
	RunnerOnly int `json:"runnerOnly"`
	// Lines are what the build prints for the run, in order.
	Lines []string `json:"lines"`
	// Dir is the package's folder, where go test ran it, so the build knows which packages
	// reported.
	Dir string `json:"dir"`
}

// Write puts s in a new file in dir.
func Write(dir string, s Status) error {
	file, err := os.CreateTemp(dir, "status-*.json")
	if err != nil {
		return err
	}
	err = json.NewEncoder(file).Encode(s)
	return errors.Join(err, file.Close())
}

// Read is every status in dir, in file name order.
func Read(dir string) ([]Status, error) {
	names, err := filepath.Glob(filepath.Join(dir, "status-*.json"))
	if err != nil {
		return nil, err
	}
	sort.Strings(names)
	found := make([]Status, 0, len(names))
	for _, name := range names {
		raw, err := os.ReadFile(name) //nolint:gosec // the build's own status folder
		if err != nil {
			return nil, err
		}
		var s Status
		if err := json.Unmarshal(raw, &s); err != nil {
			return nil, err
		}
		found = append(found, s)
	}
	return found, nil
}
