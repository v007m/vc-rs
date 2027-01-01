package yamlout

import (
	"math"
	"testing"
)

func TestNumbersAreWrittenAsJavaScriptWritesThem(t *testing.T) {
	cases := []struct {
		value any
		want  string
	}{
		{int64(0), "0"},
		{int64(-42), "-42"},
		{uint64(math.MaxUint64), "18446744073709551615"},
		{2.0, "2"},
		{1.5, "1.5"},
		{math.Copysign(0, -1), "-0"},
		{0.0, "0"},
		{1e21, "1e+21"},
		{1e20, "100000000000000000000"},
		{123456789012345680000.0, "123456789012345680000"},
		{0.000001, "0.000001"},
		{0.0000001, "1e-7"},
		{-1.25e-10, "-1.25e-10"},
		{0.30000000000000004, "0.30000000000000004"},
		{1.7976931348623157e308, "1.7976931348623157e+308"},
		{5e-324, "5e-324"},
		{123.456, "123.456"},
		{float32(0.5), "0.5"},
		{7, "7"},
	}
	for _, c := range cases {
		got, err := Number(c.value)
		if err != nil || got != c.want {
			t.Errorf("Number(%v) = %q, %v; want %q", c.value, got, err, c.want)
		}
	}
}

func TestNumbersWithNoYAMLFormAreRefused(t *testing.T) {
	for _, value := range []any{math.Inf(1), math.Inf(-1), math.NaN(), "1"} {
		if got, err := Number(value); err == nil {
			t.Errorf("Number(%v) = %q, want an error", value, got)
		}
	}
}
