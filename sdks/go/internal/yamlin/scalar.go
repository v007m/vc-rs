package yamlin

import (
	"fmt"
	"math"
	"regexp"
	"strconv"
	"strings"

	"go.yaml.in/yaml/v3"
)

var (
	coreNull  = regexp.MustCompile(`^(?:~|null|Null|NULL|)$`)
	coreBool  = regexp.MustCompile(`^(?:true|True|TRUE|false|False|FALSE)$`)
	coreInt   = regexp.MustCompile(`^(?:[-+]?[0-9]+|0o[0-7]+|0x[0-9a-fA-F]+)$`)
	coreFloat = regexp.MustCompile(`^(?:[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)(?:[eE][-+]?[0-9]+)?|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))$`)
)

// scalarTags are the tags a scalar may carry, each with how its text becomes a value.
var scalarTags = map[string]func(text string) (any, error){
	"!!str":   func(text string) (any, error) { return text, nil },
	"!!null":  func(string) (any, error) { return nil, nil },
	"!!bool":  func(text string) (any, error) { return strings.EqualFold(text, "true"), nil },
	"!!int":   parseInt,
	"!!float": parseFloat,
}

// scalar is a scalar node's value: quoted and block text is text, an explicit tag is kept, and a
// plain scalar is resolved by the core schema.
func scalar(n *yaml.Node) (any, error) {
	tag := "!!str"
	switch {
	case n.Style&yaml.TaggedStyle != 0:
		tag = n.ShortTag()
	case n.Style&(yaml.DoubleQuotedStyle|yaml.SingleQuotedStyle|yaml.LiteralStyle|yaml.FoldedStyle) == 0:
		tag = coreTag(n.Value)
	}
	parse, ok := scalarTags[tag]
	if !ok {
		return nil, fmt.Errorf("line %d: the tag %s is not supported", n.Line, tag)
	}
	value, err := parse(n.Value)
	if err != nil {
		return nil, fmt.Errorf("line %d: %w", n.Line, err)
	}
	return value, nil
}

// coreTag is the tag the core schema gives a plain scalar.
func coreTag(text string) string {
	switch {
	case coreNull.MatchString(text):
		return "!!null"
	case coreBool.MatchString(text):
		return "!!bool"
	case coreInt.MatchString(text):
		return "!!int"
	case coreFloat.MatchString(text):
		return "!!float"
	}
	return "!!str"
}

func parseInt(text string) (any, error) {
	sign, body := "", text
	if strings.HasPrefix(body, "-") || strings.HasPrefix(body, "+") {
		sign, body = body[:1], body[1:]
	}
	base := 10
	if strings.HasPrefix(body, "0o") || strings.HasPrefix(body, "0x") {
		base, body = map[byte]int{'o': 8, 'x': 16}[body[1]], body[2:]
	}
	if sign == "+" {
		sign = ""
	}
	if n, err := strconv.ParseInt(sign+body, base, 64); err == nil {
		return n, nil
	}
	if n, err := strconv.ParseUint(body, base, 64); err == nil && sign == "" {
		return n, nil
	}
	return nil, fmt.Errorf("the integer %s is out of range", text)
}

func parseFloat(text string) (any, error) {
	lower := strings.ToLower(text)
	switch {
	case strings.HasSuffix(lower, ".inf"):
		return math.Inf(map[bool]int{true: -1, false: 1}[strings.HasPrefix(lower, "-")]), nil
	case lower == ".nan":
		return math.NaN(), nil
	}
	f, err := strconv.ParseFloat(text, 64)
	if err != nil {
		return nil, fmt.Errorf("the number %s is out of range", text)
	}
	return f, nil
}
