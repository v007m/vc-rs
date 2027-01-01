package vc

import (
	"encoding/json"
	"fmt"
	"reflect"
	"sort"
	"strconv"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/gen/resultsv1"
	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

// The engine's own result messages, as protobuf Go types (D1054).
type (
	// PlannedInstance is one test instance a run would run.
	PlannedInstance = enginev1.PlannedInstance
	// RunSummary is one run of the history.
	RunSummary = resultsv1.Run
	// RunDetail is one run of the history with its tests, summaries and conversations.
	RunDetail = enginev1.GetRunResponse
	// CheckResult is one check of a call.
	CheckResult = resultsv1.Check
	// Exchange is a call's request and response, redacted.
	Exchange = resultsv1.Exchange
)

// Overrides are profiles and `--set` values over the project's, for one operation.
type Overrides struct {
	Profile []string
	Sets    map[string]string
}

// Selection is which tests, as `vc run` selects them.
type Selection struct {
	Select         []string
	Tags           []string
	Paths          []string
	Grep           string
	IncludeSkipped bool
}

// PlanOptions are a plan's selection, overrides and repeat count (0: the config's).
type PlanOptions struct {
	Selection
	Overrides
	Repeat int
}

// Plan is the test instances a run would run, in order, as `vc plan` gives them.
type Plan struct {
	Line        string
	Tree        string
	Instances   int
	Notices     []string
	Planned     []*PlannedInstance
	Diagnostics []Diagnostic
}

// RunnerOnly is work Export left out: it calls inline functions only this process holds.
type RunnerOnly struct {
	Path string
	// Test is the test's full ID; empty when the whole file was left out.
	Test      string
	Callbacks []CallbackEntry
}

// Export is the added files as `vc` would format them, and the work only this process can run.
type Export struct {
	Files       map[string]string
	Diagnostics []Diagnostic
	RunnerOnly  []RunnerOnly
}

// CallOptions are a call's overrides, and Keep to keep what it made.
type CallOptions struct {
	Overrides
	Keep bool
}

// SavedValue is a value a call saved: its name, where it came from as written, and its value.
type SavedValue struct {
	Name   string
	Source string
	Value  string
}

// CallResult is one api sent as `vc call` sends it.
type CallResult struct {
	Exit int
	OK   bool
	Text string
	// Status is the response's status; 0 when it had none.
	Status   int
	Body     any
	Saved    []SavedValue
	Notices  []string
	Checks   []*CheckResult
	Exchange *Exchange
}

// ListRunsOptions filter the run history.
type ListRunsOptions struct {
	Limit    int
	Kind     string
	Profile  string
	Branch   string
	Schedule string
}

// setList is `key=value` pairs as `--set` takes them, sorted by key.
func setList(values map[string]string) []string {
	out := make([]string, 0, len(values))
	for _, key := range sortedKeys(values) {
		out = append(out, key+"="+values[key])
	}
	return out
}

// varList is a call's vars as `name=value` pairs, sorted by name, written as the TypeScript and
// Python SDKs write them: numbers as JavaScript writes them, booleans as true and false. A
// value with no such form is an *OptionError.
func varList(vars Map) ([]string, error) {
	out := make([]string, 0, len(vars))
	for _, name := range sortedKeys(vars) {
		text, err := varText(vars[name])
		if err != nil {
			return nil, &OptionError{Option: "vars." + name, Message: err.Error()}
		}
		out = append(out, name+"="+text)
	}
	return out, nil
}

func sortedKeys[V any](values map[string]V) []string {
	keys := make([]string, 0, len(values))
	for key := range values {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	return keys
}

func varText(value any) (string, error) {
	v := reflect.ValueOf(value)
	switch v.Kind() {
	case reflect.String:
		return v.String(), nil
	case reflect.Bool:
		return strconv.FormatBool(v.Bool()), nil
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		return yamlout.Number(v.Int())
	case reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64:
		return yamlout.Number(v.Uint())
	case reflect.Float32:
		return yamlout.Number(float32(v.Float()))
	case reflect.Float64:
		return yamlout.Number(v.Float())
	}
	return "", fmt.Errorf("a var is a string, number or boolean, not %T", value)
}

func optionalText(text string) *string {
	if text == "" {
		return nil
	}
	return &text
}

func planRequest(opts PlanOptions, program string) *enginev1.PlanRequest {
	req := &enginev1.PlanRequest{
		Selection: &enginev1.Selection{Ids: opts.Select, Tags: opts.Tags, Paths: opts.Paths,
			Grep: optionalText(opts.Grep), IncludeSkipped: opts.IncludeSkipped},
		Profiles: opts.Profile, Sets: setList(opts.Sets), Program: program,
	}
	if opts.Repeat > 0 {
		repeat := uint32(opts.Repeat) //nolint:gosec // a repeat count, far below 2^32
		req.Repeat = &repeat
	}
	return req
}

func planOf(resp *enginev1.PlanResponse, diagnostics []Diagnostic) *Plan {
	return &Plan{Line: resp.GetLine(), Tree: resp.GetTree(), Instances: int(resp.GetInstances()),
		Notices: resp.GetNotices(), Planned: resp.GetPlanned(), Diagnostics: diagnostics}
}

func callResult(resp *enginev1.CallResponse) *CallResult {
	out := &CallResult{Exit: int(resp.GetExit()), OK: resp.GetExit() == 0, Text: resp.GetText(),
		Notices: resp.GetNotices(), Checks: resp.GetChecks(), Exchange: resp.GetExchange()}
	var response struct {
		Status json.RawMessage `json:"status"`
		Body   any             `json:"body"`
	}
	if json.Unmarshal([]byte(resp.GetResponseJson()), &response) == nil {
		_ = json.Unmarshal(response.Status, &out.Status)
		out.Body = response.Body
	}
	for _, s := range resp.GetSaved() {
		out.Saved = append(out.Saved, SavedValue{Name: s.GetName(), Source: s.GetFrom(), Value: s.GetValue()})
	}
	return out
}
