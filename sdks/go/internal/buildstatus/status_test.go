package buildstatus

import (
	"reflect"
	"testing"
)

func TestStatusesAreReadBackAsWritten(t *testing.T) {
	dir := t.TempDir()
	one := Status{Written: []string{Root + "a.test.yaml"}, RunnerOnly: 1, Lines: []string{"skipped a"}}
	two := Status{Failed: true, Lines: []string{"error: the code tests do not compile"}}
	for _, s := range []Status{one, two} {
		if err := Write(dir, s); err != nil {
			t.Fatal(err)
		}
	}
	found, err := Read(dir)
	if err != nil || len(found) != 2 {
		t.Fatalf("read %v %v", found, err)
	}
	if !reflect.DeepEqual(found[0], one) && !reflect.DeepEqual(found[1], one) {
		t.Errorf("read %+v", found)
	}
}
