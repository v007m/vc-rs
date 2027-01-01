package yamlin

import (
	"errors"
	"fmt"
	"io"
	"strings"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
	"go.yaml.in/yaml/v3"
)

// maxDepth is the deepest nesting read, so an alias cycle cannot recurse without end.
const maxDepth = 256

// maxValues is the most values one document may expand to, so aliases of aliases cannot grow a
// small file into a huge tree.
const maxValues = 1 << 20

// reader turns nodes into values within the budget.
type reader struct {
	left int
}

// Document is one YAML document's node tree, with positions.
type Document struct {
	root *yaml.Node
}

// Compose is the node tree of text's one document; an empty text has no root.
func Compose(text string) (Document, error) {
	dec := yaml.NewDecoder(strings.NewReader(text))
	var doc yaml.Node
	if err := dec.Decode(&doc); err != nil {
		if errors.Is(err, io.EOF) {
			return Document{}, nil
		}
		return Document{}, err
	}
	var more yaml.Node
	if err := dec.Decode(&more); !errors.Is(err, io.EOF) {
		return Document{}, errors.New("the text holds more than one YAML document")
	}
	if len(doc.Content) == 0 {
		return Document{}, nil
	}
	return Document{root: doc.Content[0]}, nil
}

// Load is the data of text's one document: nil, bool, string, int64, uint64, float64, []any and
// yamlout.Map.
func Load(text string) (any, error) {
	doc, err := Compose(text)
	if err != nil {
		return nil, err
	}
	return doc.Value()
}

// Value is the document's data.
func (d Document) Value() (any, error) {
	if d.root == nil {
		return nil, nil
	}
	r := reader{left: maxValues}
	return r.value(d.root, 0)
}

func (r *reader) value(n *yaml.Node, depth int) (any, error) {
	r.left--
	if depth > maxDepth || r.left < 0 {
		return nil, fmt.Errorf("line %d: the document nests too deep or expands too far", n.Line)
	}
	switch n.Kind {
	case yaml.AliasNode:
		return r.value(n.Alias, depth+1)
	case yaml.MappingNode:
		return r.mapping(n, depth)
	case yaml.SequenceNode:
		items := make([]any, len(n.Content))
		for i, item := range n.Content {
			v, err := r.value(item, depth+1)
			if err != nil {
				return nil, err
			}
			items[i] = v
		}
		return items, nil
	case yaml.DocumentNode:
		return nil, fmt.Errorf("line %d: a document inside a document", n.Line)
	}
	return scalar(n)
}

func (r *reader) mapping(n *yaml.Node, depth int) (any, error) {
	out := make(yamlout.Map, 0, len(n.Content)/2)
	seen := map[string]bool{}
	for i := 0; i+1 < len(n.Content); i += 2 {
		key, err := keyText(n.Content[i])
		if err != nil {
			return nil, err
		}
		if seen[key] {
			return nil, fmt.Errorf("line %d: the key %q appears twice in one map", n.Content[i].Line, key)
		}
		seen[key] = true
		v, err := r.value(n.Content[i+1], depth+1)
		if err != nil {
			return nil, err
		}
		out = append(out, yamlout.Pair{Key: key, Value: v})
	}
	return out, nil
}

// keyText is a map key's text; a key that is a map or a list is an error.
func keyText(n *yaml.Node) (string, error) {
	if n.Kind == yaml.AliasNode && n.Alias != nil {
		n = n.Alias
	}
	if n.Kind != yaml.ScalarNode {
		return "", fmt.Errorf("line %d: a map key must be a scalar", n.Line)
	}
	return n.Value, nil
}
