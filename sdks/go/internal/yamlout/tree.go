package yamlout

// Pair is one key of a mapping and its value.
type Pair struct {
	Key   string
	Value any
}

// Map is a mapping in the order it is written. A tree's values are nil, bool, string, int64,
// uint64, float64, []any and Map.
type Map []Pair

// Get is the value of key, and whether the map holds it.
func (m Map) Get(key string) (any, bool) {
	for _, pair := range m {
		if pair.Key == key {
			return pair.Value, true
		}
	}
	return nil, false
}
