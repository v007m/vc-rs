package vc

import (
	"github.com/v007m/vc-rs/sdks/go/internal/gen/enginev1"
	"github.com/v007m/vc-rs/sdks/go/internal/gen/resultsv1"
	"google.golang.org/protobuf/proto"
)

// TestResult is one test instance's result, as a testFinished event gives it.
type TestResult = resultsv1.Test

// readAs reads e's data into m when e is of kind.
func readAs[M proto.Message](e Event, kind string, m M) (M, bool) {
	if e.Type != kind || decode(e.Data, m) != nil {
		var zero M
		return zero, false
	}
	return m, true
}

// Test is a testFinished event's result; false for other events.
func (e Event) Test() (*TestResult, bool) {
	f, ok := readAs(e, "testFinished", &enginev1.TestFinished{})
	if !ok || f.GetTest() == nil {
		return nil, false
	}
	return f.GetTest(), true
}

// Summary is a summaryFinished event's summary; false for other events.
func (e Event) Summary() (*SummaryResult, bool) {
	f, ok := readAs(e, "summaryFinished", &enginev1.SummaryFinished{})
	if !ok || f.GetSummary() == nil {
		return nil, false
	}
	return f.GetSummary(), true
}

// Conversation is a conversed event's conversation; false for other events.
func (e Event) Conversation() (*Conversation, bool) {
	return readAs(e, "conversed", &enginev1.Conversed{})
}
