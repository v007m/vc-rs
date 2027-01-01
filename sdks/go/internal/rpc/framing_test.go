package rpc

import (
	"errors"
	"io"
	"math"
	"strings"
	"testing"
)

func frames(t *testing.T, stream string) ([]string, error) {
	t.Helper()
	r := NewFrameReader(strings.NewReader(stream))
	var out []string
	for {
		body, err := r.Next()
		if errors.Is(err, io.EOF) {
			return out, nil
		}
		if err != nil {
			if _, again := r.Next(); !errors.Is(again, err) {
				t.Errorf("a second Next gave %v, want the first error", again)
			}
			return out, err
		}
		out = append(out, string(body))
	}
}

func TestEncodeWritesCompactJSONWithItsLength(t *testing.T) {
	got, err := Encode(map[string]any{"a": "<é>", "b": []int{1}})
	if err != nil || string(got) != "Content-Length: 20\r\n\r\n{\"a\":\"<é>\",\"b\":[1]}" {
		t.Errorf("got %q %v", got, err)
	}
	if _, err := Encode(math.NaN()); err == nil {
		t.Error("NaN encoded")
	}
	if _, err := Encode(strings.Repeat("x", MaxMessage)); err == nil || !strings.Contains(err.Error(), "limit") {
		t.Errorf("an oversized message: %v", err)
	}
}

func TestFramesAreCutFromLFAndCRLFStreams(t *testing.T) {
	stream := "Content-Length: 2\r\n\r\n{}" + "X-Other: 1\ncontent-length: 9\nContent-Length:  3 \n\n[1]" + "Content-Length: 4\r\n\r\n\"é\""
	got, err := frames(t, stream)
	if err != nil || strings.Join(got, "|") != `{}|[1]|"é"` {
		t.Errorf("got %q %v", got, err)
	}
}

func TestBadFramesFailTheStream(t *testing.T) {
	cases := map[string]string{
		"Content-Length: x\r\n\r\n":                             "not a number",
		"Content-Length: -1\r\n\r\n":                            "not a number",
		"Content-Length: 99999999999999999999999\r\n\r\n":       "over the",
		"Content-Length: 16777217\r\n\r\n":                      "over the",
		"X: 1\r\n\r\n":                                          "no Content-Length",
		"X: " + strings.Repeat("a", 1100) + "\r\n":              "header line is over",
		strings.Repeat("X: "+strings.Repeat("a", 900)+"\n", 10): "never ends",
		"Content-Length: 5\r\n\r\n{}":                           "ended inside a message",
		"Content-Length: 2\r\n":                                 "ended inside a header",
		"Content-Length: 2\r\n\r\n\xff\xfe":                     "not UTF-8",
		"X: \xff\r\n":                                           "not UTF-8",
	}
	for stream, want := range cases {
		_, err := frames(t, stream)
		var fe *FramingError
		if !errors.As(err, &fe) || !strings.Contains(err.Error(), want) {
			t.Errorf("%.30q: got %v, want %q", stream, err, want)
		}
	}
}
