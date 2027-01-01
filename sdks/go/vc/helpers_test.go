package vc

import (
	"fmt"
	"strings"
	"testing"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

// built is value built at the root, with its sites.
func built(t *testing.T, value any) (any, *SiteMap) {
	t.Helper()
	sites := newSiteMap()
	tree, err := buildValue(value, buildCtx{sites: sites})
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	return tree, sites
}

// buildErr is the error building value gives.
func buildErr(t *testing.T, value any) *BuildError {
	t.Helper()
	_, err := buildValue(value, buildCtx{sites: newSiteMap()})
	be, ok := err.(*BuildError)
	if !ok {
		t.Fatalf("build gave %v, want a *BuildError", err)
	}
	return be
}

// plain is a built tree as compact text: maps in their order as {k: v}, lists as [a, b].
func plain(tree any) string {
	switch v := tree.(type) {
	case yamlout.Map:
		parts := make([]string, len(v))
		for i, pair := range v {
			parts[i] = pair.Key + ": " + plain(pair.Value)
		}
		return "{" + strings.Join(parts, ", ") + "}"
	case []any:
		parts := make([]string, len(v))
		for i, item := range v {
			parts[i] = plain(item)
		}
		return "[" + strings.Join(parts, ", ") + "]"
	case string:
		return fmt.Sprintf("%q", v)
	case nil:
		return "null"
	default:
		return fmt.Sprint(v)
	}
}

func wantPlain(t *testing.T, value any, want string) {
	t.Helper()
	tree, _ := built(t, value)
	if got := plain(tree); got != want {
		t.Errorf("built\n got %s\nwant %s", got, want)
	}
}
