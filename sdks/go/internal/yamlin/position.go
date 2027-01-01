package yamlin

import "go.yaml.in/yaml/v3"

// before reports whether n starts at or before line and column.
func before(n *yaml.Node, line, column int) bool {
	return n.Line < line || (n.Line == line && n.Column <= column)
}

// PathAt is the path of the deepest node at a 1-based line and column: keys are strings and list
// indexes ints. A node runs from its start to the start of the next one at its level.
func (d Document) PathAt(line, column int) []any {
	path := []any{}
	for n := d.root; n != nil; {
		next, segment := childAt(n, line, column)
		if next == nil {
			break
		}
		path = append(path, segment)
		n = next
	}
	return path
}

func childAt(n *yaml.Node, line, column int) (*yaml.Node, any) {
	switch n.Kind {
	case yaml.MappingNode:
		return valueAt(n, line, column)
	case yaml.SequenceNode:
		for i := len(n.Content) - 1; i >= 0; i-- {
			if before(n.Content[i], line, column) {
				return n.Content[i], i
			}
		}
	}
	return nil, nil
}

// valueAt is the value of the last key of a map that starts at or before line and column.
func valueAt(n *yaml.Node, line, column int) (*yaml.Node, any) {
	for i := len(n.Content) - 2; i >= 0; i -= 2 {
		if k := n.Content[i]; k.Kind == yaml.ScalarNode && before(k, line, column) {
			return n.Content[i+1], k.Value
		}
	}
	return nil, nil
}

// Walk visits every node and every map key with its 1-based line and its path, parents first.
func (d Document) Walk(visit func(line int, path []any)) {
	if d.root != nil {
		walk(d.root, []any{}, visit)
	}
}

func walk(n *yaml.Node, path []any, visit func(line int, path []any)) {
	visit(n.Line, path)
	switch n.Kind {
	case yaml.MappingNode:
		for i := 0; i+1 < len(n.Content); i += 2 {
			if k := n.Content[i]; k.Kind == yaml.ScalarNode {
				at := append(path[:len(path):len(path)], k.Value)
				visit(k.Line, at)
				walk(n.Content[i+1], at, visit)
			}
		}
	case yaml.SequenceNode:
		for i, item := range n.Content {
			walk(item, append(path[:len(path):len(path)], i), visit)
		}
	}
}
