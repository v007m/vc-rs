package rpc

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"strconv"
	"strings"
	"unicode/utf8"
)

// MaxMessage is the largest message either side sends, as `vc sdk serve` caps it.
const MaxMessage = 16 << 20

const (
	// maxHeader is the most header bytes read before a header block is called malformed.
	maxHeader = 8 << 10
	// maxLine is the longest header line, its line ending included.
	maxLine = 1 << 10
)

// FramingError is a stream that does not follow the Content-Length framing.
type FramingError struct {
	Reason string
}

func (e *FramingError) Error() string { return e.Reason }

func framing(format string, args ...any) error {
	return &FramingError{Reason: fmt.Sprintf(format, args...)}
}

// Encode is one message as compact JSON with its Content-Length header; an error past
// MaxMessage or for a value that is not JSON.
func Encode(message any) ([]byte, error) {
	var body bytes.Buffer
	enc := json.NewEncoder(&body)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(message); err != nil {
		return nil, err
	}
	data := bytes.TrimSuffix(body.Bytes(), []byte("\n"))
	if len(data) > MaxMessage {
		return nil, framing("a message of %d bytes is over the %d-byte limit", len(data), MaxMessage)
	}
	return append([]byte("Content-Length: "+strconv.Itoa(len(data))+"\r\n\r\n"), data...), nil
}

// FrameReader cuts a byte stream into message bodies. After an error it gives the same error.
type FrameReader struct {
	r      *bufio.Reader
	failed error
}

// NewFrameReader reads frames from r.
func NewFrameReader(r io.Reader) *FrameReader {
	return &FrameReader{r: bufio.NewReaderSize(r, 64<<10)}
}

// Next is the next message body, valid UTF-8; io.EOF at a clean end of the stream.
func (f *FrameReader) Next() ([]byte, error) {
	if f.failed != nil {
		return nil, f.failed
	}
	body, err := f.next()
	if err != nil {
		f.failed = err
	}
	return body, err
}

func (f *FrameReader) next() ([]byte, error) {
	length, err := f.header()
	if err != nil {
		return nil, err
	}
	body := make([]byte, length)
	if _, err := io.ReadFull(f.r, body); err != nil {
		return nil, framing("the stream ended inside a message: %v", err)
	}
	if !utf8.Valid(body) {
		return nil, framing("a message body is not UTF-8")
	}
	return body, nil
}

// header reads a header block: LF or CRLF lines, unknown headers skipped, the last
// Content-Length winning.
func (f *FrameReader) header() (int, error) {
	length, used := -1, 0
	for first := true; ; first = false {
		line, err := f.line(first, used)
		if err != nil {
			return 0, err
		}
		used += len(line)
		text := strings.TrimRight(string(line), " \t\r\n")
		if text == "" {
			return blockEnd(length)
		}
		found, ok, err := headerLength(text)
		if err != nil {
			return 0, err
		}
		if ok {
			length = found
		}
	}
}

// blockEnd is the body's length at the blank line that ends a header block.
func blockEnd(length int) (int, error) {
	if length < 0 {
		return 0, framing("a message has no Content-Length header")
	}
	return length, nil
}

// line is one header line, after used bytes of its block; io.EOF only before the first byte of
// a header block.
func (f *FrameReader) line(first bool, used int) ([]byte, error) {
	line, err := f.r.ReadSlice('\n')
	switch {
	case used+len(line) > maxHeader:
		return nil, framing("a header block never ends")
	case len(line) > maxLine || errors.Is(err, bufio.ErrBufferFull):
		return nil, framing("a header line is over %d bytes", maxLine)
	case errors.Is(err, io.EOF) && first && len(line) == 0:
		return nil, io.EOF
	case err != nil:
		return nil, framing("the stream ended inside a header: %v", err)
	case !utf8.Valid(line):
		return nil, framing("a header line is not UTF-8")
	}
	return line, nil
}

// headerLength is a header line's Content-Length, if it is one.
func headerLength(line string) (int, bool, error) {
	name, value, found := strings.Cut(line, ":")
	if !found || !strings.EqualFold(strings.TrimSpace(name), "content-length") {
		return 0, false, nil
	}
	value = strings.TrimSpace(value)
	if value == "" || strings.Trim(value, "0123456789") != "" {
		return 0, false, framing("Content-Length is not a number: %s", value)
	}
	length, err := strconv.Atoi(value)
	if err != nil || length > MaxMessage {
		return 0, false, framing("a message of %s bytes is over the %d-byte limit", value, MaxMessage)
	}
	return length, true, nil
}
