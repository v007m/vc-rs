package vctest

import (
	"strings"
	"testing"
	"time"

	"github.com/v007m/vc-rs/sdks/go/internal/gen/resultsv1"
	"google.golang.org/protobuf/proto"
)

func TestTheOthersOfATimedOutFileGetTheWaitMessage(t *testing.T) {
	f := grouped(planned("a#x", "a#y"))[0]
	fr := newFileRun(&session{}, f)
	fr.choose(f.instances[0])
	fr.choose(f.instances[1])
	if o := fr.settle(f.instances[0], 10*time.Millisecond); !strings.HasPrefix(o.why, "vc gave no result for a#x within 10ms") {
		t.Fatalf("got %q", o.why)
	}
	fr.settleAll(map[key]chan outcome{f.instances[1].key: fr.slots[f.instances[1].key]}, "the run was cancelled: context canceled")
	if o := fr.settle(f.instances[1], time.Hour); !strings.HasPrefix(o.why, "vc gave no result for a#y within 10ms: the run was cancelled") {
		t.Errorf("got %q", o.why)
	}
}

func TestAnInstanceTheTimeoutsCancelSkippedGetsTheWaitMessage(t *testing.T) {
	f := grouped(planned("a#x"))[0]
	fr := newFileRun(&session{}, f)
	skipped := &resultsv1.Test{Id: "a#x", Status: resultsv1.TestStatus_TEST_STATUS_SKIPPED, SkipReason: proto.String("cancelled")}
	if o := fr.outcomeOf(skipped); o.test != skipped {
		t.Errorf("before any wait ran out: %+v", o)
	}
	fr.timedOut(time.Second, nil)
	if o := fr.outcomeOf(skipped); o.test != nil || !strings.HasPrefix(o.why, "vc gave no result for a#x within 1s") {
		t.Errorf("after: %+v", o)
	}
	own := &resultsv1.Test{Id: "a#x", Status: resultsv1.TestStatus_TEST_STATUS_SKIPPED, SkipReason: proto.String("not today")}
	if o := fr.outcomeOf(own); o.test != own {
		t.Errorf("a skip of its own: %+v", o)
	}
}
