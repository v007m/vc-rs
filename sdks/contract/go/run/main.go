// Command run is the contract suite's Go side (D339): it runs one scenario's code tests through
// the SDK.
//
// Usage: go -C sdks/contract run ./go/run <scenarioDir> <projectRoot> <outDir>
//
// scenarioDir/scenario.go is a package whose Files are the scenario's (file builder, source path)
// pairs; Go cannot load a package at run time, so each is imported below and picked by the
// folder's name. Each pair is added to a project at projectRoot, whose own YAML (config and apis)
// the run uses, and the run's ctrf.json lands in outDir. The run is recorded, as an unrecorded run
// writes no report files (D670). vc writes reports only inside the project (V5132), so an outDir
// outside it is filled from .vibranium/contract/go. Exits 0 once the run returns, whatever its
// status; 1 when the SDK fails, 2 for bad arguments. VIBRANIUM_BIN names the vc.
package main

import (
	"context"
	"fmt"
	"os"
	"path/filepath"

	"github.com/v007m/vc-rs/sdks/contract/go/scenario"
	"github.com/v007m/vc-rs/sdks/contract/scenarios/auth"
	echosearch "github.com/v007m/vc-rs/sdks/contract/scenarios/echo-search"
	"github.com/v007m/vc-rs/sdks/contract/scenarios/polling"
	signupexamples "github.com/v007m/vc-rs/sdks/contract/scenarios/signup-examples"
	userscrud "github.com/v007m/vc-rs/sdks/contract/scenarios/users-crud"
	"github.com/v007m/vc-rs/sdks/go/vc"
)

// scenarios are the Files of each scenario, by its folder's name.
var scenarios = map[string][]scenario.File{
	"auth":            auth.Files,
	"echo-search":     echosearch.Files,
	"polling":         polling.Files,
	"signup-examples": signupexamples.Files,
	"users-crud":      userscrud.Files,
}

// copied is where the run writes its reports when outDir lies outside the project.
const copied = ".vibranium/contract/go"

func main() {
	os.Exit(run(os.Args[1:]))
}

func run(args []string) int {
	if len(args) != 3 {
		fmt.Fprintln(os.Stderr, "usage: go run ./go/run <scenarioDir> <projectRoot> <outDir>")
		return 2
	}
	files, ok := scenarios[filepath.Base(args[0])]
	if !ok {
		fmt.Fprintf(os.Stderr, "no Go side for scenario %s: import it in go/run/main.go\n", args[0])
		return 2
	}
	status, err := runFiles(files, args[1], args[2])
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	fmt.Printf("%s: %d files\n", status, len(files))
	return 0
}

// runFiles adds files to the project at root, runs them and leaves the ctrf report in out.
func runFiles(files []scenario.File, root, out string) (vc.RunStatus, error) {
	root, err := filepath.Abs(root)
	if err != nil {
		return "", err
	}
	out, err = filepath.Abs(out)
	if err != nil {
		return "", err
	}
	rel, err := filepath.Rel(root, out)
	outside := err != nil || !filepath.IsLocal(rel)
	folder := filepath.ToSlash(rel)
	if outside {
		folder = copied
	}
	status, err := runIn(files, root, folder)
	if err != nil || !outside {
		return status, err
	}
	return status, os.CopyFS(out, os.DirFS(filepath.Join(root, filepath.FromSlash(folder))))
}

// runIn runs files in the project at root with the ctrf report written to folder.
func runIn(files []scenario.File, root, folder string) (vc.RunStatus, error) {
	p, err := vc.Open(vc.ProjectOptions{Root: root})
	if err != nil {
		return "", err
	}
	defer func() { _ = p.Close() }()
	for _, f := range files {
		if err = p.Add(f.Builder, f.Source); err != nil {
			return "", err
		}
	}
	r, err := p.Run(context.Background(), vc.RunOptions{Reports: []string{"ctrf"}, Out: folder})
	if err != nil {
		return "", err
	}
	result, err := r.Wait()
	if err != nil {
		return "", err
	}
	return result.Status, nil
}
