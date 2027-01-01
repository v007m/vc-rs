package yamlout

import "strings"

// chomp is the block's chomp indicator, the value without its trailing white space, and that
// white space.
func chomp(value string) (string, string, string) {
	endStart := len(strings.TrimRight(value, "\n\t "))
	end := value[endStart:]
	newline := strings.IndexByte(end, '\n')
	switch {
	case newline == -1:
		return "-", value[:endStart], end
	case value == end || newline != len(end)-1:
		return "+", value[:endStart], end
	}
	return "", value[:endStart], end
}

// lead is whether the text starts with a space, its leading line breaks, and the rest.
func lead(value string) (bool, string, string) {
	withSpace, newlineAt := false, -1
	for at := 0; at < len(value) && (value[at] == ' ' || value[at] == '\n'); at++ {
		if value[at] == ' ' {
			withSpace = true
		} else {
			newlineAt = at
		}
	}
	start := value[:newlineAt+1]
	return withSpace, start, value[len(start):]
}

// endBreaks puts indent after each run of line breaks in the trailing white space that does
// not reach its end.
func endBreaks(end, indent string) string {
	var b strings.Builder
	for i := 0; i < len(end); {
		if end[i] != '\n' {
			b.WriteByte(end[i])
			i++
			continue
		}
		j := i
		for j < len(end) && end[j] == '\n' {
			j++
		}
		b.WriteString(end[i:j])
		if j < len(end) {
			b.WriteString(indent)
		}
		i = j
	}
	return b.String()
}

// blockLiteral is the library's blockString as a literal (`|`) block; lineWidth 0 never folds.
func blockLiteral(value string, c ctx) text {
	if trailingSpace.MatchString(value) {
		return text{s: quoted(value, c)}
	}
	indent := markerIndent(c, value)
	if c.indent == "" && c.forceBlockIndent {
		indent = "  "
	}
	if value == "" {
		return text{s: "|\n"}
	}
	indicator, body, end := chomp(value)
	if end != "" {
		end = endBreaks(strings.TrimSuffix(end, "\n"), indent)
	}
	withSpace, start, rest := lead(body)
	header := indicator
	if withSpace {
		header = "1" + indicator
		if indent != "" {
			header = "2" + indicator
		}
	}
	written := "|" + header + "\n" + indent + afterEach(start, indent) + afterEach(rest, indent) + end
	return text{s: written, keep: indicator == "+"}
}
