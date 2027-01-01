package yamlout

import (
	"regexp"
	"strconv"
	"strings"
	"unicode/utf8"
)

// minMultiline is the shortest JSON text a double-quoted scalar breaks its `\n`s in.
const minMultiline = 40

var (
	docMarker     = regexp.MustCompile(`(?m)^(%|---|\.\.\.)`)
	control       = regexp.MustCompile(`[\x00-\x08\x0b-\x1f\x{7f}-\x{9f}]`)
	flowIndicator = regexp.MustCompile(`[\[\]{},]`)
	plainBad      = regexp.MustCompile("^[\\n\\t ,\\[\\]{}#&*!|>'\"%@`]|^[?-]\\z|^[?-][ \\t]|[\\n:][ \\t]|[ \\t]\\n|[\\n\\t ]#|[\\n\\t :]\\z")
	spaceAtBreak  = regexp.MustCompile(`[ \t]\n|\n[ \t]`)
	trailingSpace = regexp.MustCompile(`\n[\t ]+\z`)
	newlines      = regexp.MustCompile(`\n+`)
	notText       = regexp.MustCompile(`\A(?:(?:[Tt]rue|TRUE|[Ff]alse|FALSE)|(?:~|[Nn]ull|NULL)?|0o[0-7]+|[-+]?[0-9]+|0x[0-9a-fA-F]+|(?:[-+]?\.(?:inf|Inf|INF)|\.nan|\.NaN|\.NAN)|[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)[eE][-+]?[0-9]+|[-+]?(?:\.[0-9]+|[0-9]+\.[0-9]*))\z`)
)

var specialEscapes = map[string]string{
	"0000": `\0`, "0007": `\a`, "000b": `\v`, "001b": `\e`,
	"0085": `\N`, "00a0": `\_`, "2028": `\L`, "2029": `\P`,
}

// ctx is the part of the npm `yaml` library's stringify context text scalars read.
type ctx struct {
	indent           string
	implicitKey      bool
	inFlow           bool
	forceBlockIndent bool
}

// text is a written scalar, and whether it ends with a keep (`+`) chomp.
type text struct {
	s    string
	keep bool
}

// sub is s[from:to] with the bounds clamped, as Python slices are.
func sub(s string, from, to int) string {
	from, to = min(max(from, 0), len(s)), min(max(to, 0), len(s))
	if from >= to {
		return ""
	}
	return s[from:to]
}

// afterEach puts suffix after each run of line breaks in s.
func afterEach(s, suffix string) string {
	return newlines.ReplaceAllStringFunc(s, func(run string) string { return run + suffix })
}

func markerIndent(c ctx, value string) string {
	if c.indent != "" {
		return c.indent
	}
	if docMarker.MatchString(value) {
		return "  "
	}
	return ""
}

// jsonText is value as JSON writes it with non-ASCII kept: only `"`, `\` and C0 controls are
// escaped, as Python's json.dumps(ensure_ascii=False) and JSON.stringify do.
func jsonText(value string) string {
	var b strings.Builder
	b.WriteByte('"')
	for _, r := range value {
		switch r {
		case '"':
			b.WriteString(`\"`)
		case '\\':
			b.WriteString(`\\`)
		case '\n':
			b.WriteString(`\n`)
		case '\r':
			b.WriteString(`\r`)
		case '\t':
			b.WriteString(`\t`)
		case '\b':
			b.WriteString(`\b`)
		case '\f':
			b.WriteString(`\f`)
		default:
			writeRune(&b, r)
		}
	}
	b.WriteByte('"')
	return b.String()
}

func writeRune(b *strings.Builder, r rune) {
	if r < 0x20 {
		b.WriteString(`\u00`)
		if r < 0x10 {
			b.WriteByte('0')
		}
		b.WriteString(strconv.FormatInt(int64(r), 16))
		return
	}
	b.WriteRune(r)
}

func unicodeEscape(code string) string {
	if special, ok := specialEscapes[code]; ok {
		return special
	}
	if strings.HasPrefix(code, "00") {
		return `\x` + code[2:]
	}
	return `\u` + code
}

// newlineEscape turns the `\n` at i into real line breaks; it gives the text and the new i.
func newlineEscape(s string, i int, indent string) (string, int) {
	out := "\n\n"
	for sub(s, i+2, i+4) == `\n` && sub(s, i+4, i+5) != `"` {
		out += "\n"
		i += 2
	}
	out += indent
	if sub(s, i+2, i+3) == " " {
		out += `\`
	}
	return out, i + 1
}

// doubleQuoted is the library's doubleQuotedString, without folding.
func doubleQuoted(value string, c ctx) string {
	s := jsonText(value)
	indent := markerIndent(c, value)
	short := utf8.RuneCountInString(s) < minMultiline
	var out strings.Builder
	start := 0
	for i := 0; i < len(s); i++ {
		if s[i] == ' ' && sub(s, i+1, i+3) == `\n` {
			out.WriteString(s[start:i] + `\ `)
			i++
			start = i
		}
		if s[i] != '\\' {
			continue
		}
		switch next := sub(s, i+1, i+2); {
		case next == "u":
			out.WriteString(s[start:i] + unicodeEscape(sub(s, i+2, i+6)))
			i += 5
			start = i + 1
		case next == "n" && !c.implicitKey && sub(s, i+2, i+3) != `"` && !short:
			out.WriteString(s[start:i])
			var breaks string
			breaks, i = newlineEscape(s, i, indent)
			out.WriteString(breaks)
			start = i + 1
		default:
			i++
		}
	}
	if start == 0 {
		return s
	}
	return out.String() + sub(s, start, len(s))
}

// singleQuoted is the library's singleQuotedString, without folding.
func singleQuoted(value string, c ctx) string {
	if (c.implicitKey && strings.Contains(value, "\n")) || spaceAtBreak.MatchString(value) {
		return doubleQuoted(value, c)
	}
	indent := markerIndent(c, value)
	body := newlines.ReplaceAllStringFunc(strings.ReplaceAll(value, "'", "''"), func(run string) string {
		return run + "\n" + indent
	})
	return "'" + body + "'"
}

// quoted is single quotes when the text holds only double quotes, else double quotes.
func quoted(value string, c ctx) string {
	if strings.Contains(value, `"`) && !strings.Contains(value, "'") {
		return singleQuoted(value, c)
	}
	return doubleQuoted(value, c)
}

// textScalar is a text scalar: plain where it reads back as the same text, else quoted or a
// literal block.
func textScalar(value string, c ctx) text {
	if control.MatchString(value) {
		return text{s: doubleQuoted(value, c)}
	}
	return plain(value, c)
}

func plain(value string, c ctx) text {
	if written, ok := quotedOrBlock(value, c); ok {
		return written
	}
	if docMarker.MatchString(value) {
		if c.indent == "" {
			c.forceBlockIndent = true
			return blockLiteral(value, c)
		}
		if c.implicitKey && c.indent == "  " {
			return text{s: quoted(value, c)}
		}
	}
	written := newlines.ReplaceAllStringFunc(value, func(run string) string { return run + "\n" + c.indent })
	if notText.MatchString(written) {
		return text{s: quoted(value, c)}
	}
	return text{s: written}
}

// quotedOrBlock is the text quoted or as a literal block when plain cannot hold it.
func quotedOrBlock(value string, c ctx) (text, bool) {
	multiline := strings.Contains(value, "\n")
	if (c.implicitKey && multiline) || (c.inFlow && flowIndicator.MatchString(value)) {
		return text{s: quoted(value, c)}, true
	}
	if plainBad.MatchString(value) {
		if c.implicitKey || c.inFlow || !multiline {
			return text{s: quoted(value, c)}, true
		}
		return blockLiteral(value, c), true
	}
	if !c.implicitKey && !c.inFlow && multiline {
		return blockLiteral(value, c), true
	}
	return text{}, false
}
