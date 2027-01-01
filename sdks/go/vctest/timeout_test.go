package vctest

import (
	"strings"
	"testing"
	"time"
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
