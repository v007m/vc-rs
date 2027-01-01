package vc

import (
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

func TestAFloat32IsWrittenAsItsOwnShortestDecimal(t *testing.T) {
	wantYAML(t, TestFile("").Vars(Obj("ratio", float32(0.1), "list", []float32{2.2})), "vars:\n  ratio: 0.1\n  list: [2.2]\n")
	if got := V("n").Pipe("default", float32(0.1)).String(); got != "${var.n | default(0.1)}" {
		t.Errorf("pipe: %s", got)
	}
	if got, _ := yamlout.Number(float32(0.3)); got != "0.3" {
		t.Errorf("Number: %s", got)
	}
	if got, err := varList(Map{"r": float32(0.1)}); err != nil || !strings.Contains(got[0], "r=0.1") || len(got[0]) != 5 {
		t.Errorf("vars: %v %v", got, err)
	}
}
