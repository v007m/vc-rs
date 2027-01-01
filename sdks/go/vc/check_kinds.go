package vc

// Status checks the status: Status(200), Status(204, 404) or Status(Is.Lt(500)).
func Status(codes ...Valueish) Check {
	switch len(codes) {
	case 0:
		return Check{err: misuse("Status needs at least one code or a matcher")}
	case 1:
		return newCheck([]string{"status"}, codes[0])
	}
	return newCheck([]string{"status"}, codes)
}

// Header is a response header's check subject.
func Header(name string) Subject { return subject("headers", name) }

// Trailer is a gRPC or HTTP trailer's check subject.
func Trailer(name string) Subject { return subject("trailers", name) }

// StatusMessage is the response's status message.
func StatusMessage() Subject { return subject("statusMessage") }

// ExitCode is a `command:` step's exit code, null when a signal ended it.
func ExitCode() Subject { return subject("exitCode") }

// Stdout is a `command:` step's standard output, raw.
func Stdout() Subject { return subject("stdout") }

// Stderr is a `command:` step's standard error, raw.
func Stderr() Subject { return subject("stderr") }

// Timing is a timing phase: Timing("total").Lt("500ms"). The phases are dns, connect, tls,
// firstByte, download and total, and an ai stream's firstToken, firstAnswerToken and perToken.
func Timing(phase string) Subject { return subject("timing", phase) }

// Rate is an ai api's output rate in tokens a second: Rate("outputTokens").Gte(20).
func Rate(metric string) Subject { return subject("rate", metric) }

// BodySize is the response body's size in bytes.
func BodySize() Subject { return subject("body", "size") }

// BodyEquals checks the whole body is value.
func BodyEquals(value Valueish) Check { return newCheck([]string{"body", "equals"}, value) }

// Schema checks the body against a JSON Schema: a file path, or the schema itself.
func Schema(value Valueish) Check { return newCheck([]string{"body", "schema"}, value) }

// CEL is a CEL check, by label.
func CEL(label, expression string) Check { return newCheck([]string{"cel", label}, expression) }

// Errors checks a GraphQL answer's `errors`.
func Errors(value Valueish) Check { return newCheck([]string{"errors"}, value) }

// RPCError checks a jsonrpc answer's `error`, matched per path as `body.match`.
func RPCError(value Valueish) Check { return newCheck([]string{"error"}, value) }

// Messages checks a stream's messages.
func Messages(value Valueish) Check { return newCheck([]string{"messages"}, value) }

// AI checks an ai api's answer, matched per path as `body.match`:
// AI(Obj("text", Is.Contains("Paris"))).
func AI(value Valueish) Check { return newCheck([]string{"ai"}, value) }

// Replace makes the test's checks replace the api's instead of adding to them.
func Replace() Check { return newCheck([]string{"replace"}, true) }

// CheckAt is any key under `expect`, as written: CheckAt([]string{"body", "match", "id"}, 1).
func CheckAt(path []string, value Valueish) Check {
	if len(path) == 0 {
		return Check{err: misuse("a check needs a path")}
	}
	return newCheck(append([]string{}, path...), value)
}

// Custom is a check run by a hook, Hook("/hooks/checks.ts#isSorted"), or by an inline Go
// function (tier 3, D340). Custom checks add up: each is one more entry.
func Custom[F Function](f F) Check {
	c := newCheck([]string{"custom"}, Obj("script", hookRef(f)))
	c.append = true
	return c
}
