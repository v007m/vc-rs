package yamlout

import (
	"fmt"
	"math"
	"strconv"
	"strings"
)

// The widest a number is written without an exponent, and the smallest exponent written as a
// plain fraction, as JavaScript's Number::toString has them.
const (
	plainLimit = 21
	smallLimit = -6
)

// Number is a number as JavaScript's String(value) writes it, so every SDK writes the same text
// (D1113); an integer keeps every digit. Infinities, NaN and values that are not numbers are
// refused.
func Number(value any) (string, error) {
	switch n := value.(type) {
	case int:
		return strconv.Itoa(n), nil
	case int64:
		return strconv.FormatInt(n, 10), nil
	case uint64:
		return strconv.FormatUint(n, 10), nil
	case float32:
		return float(Widen(n))
	case float64:
		return float(n)
	default:
		return "", fmt.Errorf("%T is not a number", value)
	}
}

func float(value float64) (string, error) {
	if math.IsInf(value, 0) || math.IsNaN(value) {
		return "", fmt.Errorf("%v has no YAML form", value)
	}
	if value == 0 {
		if math.Signbit(value) {
			return "-0", nil
		}
		return "0", nil
	}
	text := positive(math.Abs(value))
	if value < 0 {
		return "-" + text, nil
	}
	return text, nil
}

// digits are the shortest round-trip digits of a positive value, and n with
// value = 0.d1d2… × 10^n.
func digits(value float64) (string, int) {
	mantissa, exponent, _ := strings.Cut(strconv.FormatFloat(value, 'e', -1, 64), "e")
	exp, _ := strconv.Atoi(exponent)
	all := strings.TrimRight(strings.Replace(mantissa, ".", "", 1), "0")
	if all == "" {
		all = "0"
	}
	return all, exp + 1
}

func positive(value float64) string {
	ds, n := digits(value)
	k := len(ds)
	switch {
	case k <= n && n <= plainLimit:
		return ds + strings.Repeat("0", n-k)
	case 0 < n && n <= plainLimit:
		return ds[:n] + "." + ds[n:]
	case smallLimit < n && n <= 0:
		return "0." + strings.Repeat("0", -n) + ds
	}
	head := ds[:1]
	if k > 1 {
		head += "." + ds[1:]
	}
	sign := "+"
	if n-1 < 0 {
		sign = "-"
	}
	return head + "e" + sign + strconv.Itoa(abs(n-1))
}

func abs(n int) int {
	if n < 0 {
		return -n
	}
	return n
}

// Widen is a float32 as the float64 of its own shortest decimal, so float32(0.1) is 0.1 and not
// 0.10000000149011612.
func Widen(value float32) float64 {
	wide, err := strconv.ParseFloat(strconv.FormatFloat(float64(value), 'g', -1, 32), 64)
	if err != nil {
		return float64(value)
	}
	return wide
}
