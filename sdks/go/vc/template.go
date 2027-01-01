package vc

import (
	"strings"

	"github.com/v007m/vc-rs/sdks/go/internal/yamlout"
)

// Template is a `${…}` value. String gives its text, so it also works inside fmt.Sprintf.
type Template struct {
	expr string
	err  *BuildError
}

// String is the template's text, `${var.userId}`.
func (t Template) String() string {
	return "${" + t.expr + "}"
}

// Expression is the text between `${` and `}`.
func (t Template) Expression() string {
	return t.expr
}

// Pipe adds a pipe: V("name").Pipe("upper") is `${var.name | upper}`. Its arguments are
// literals: bool, a number, or text without a `'`.
func (t Template) Pipe(name string, args ...any) Template {
	call, err := pipeCall(name, args)
	if err != nil {
		return Template{expr: t.expr, err: err}
	}
	return Template{expr: t.expr + " | " + call, err: t.err}
}

func (t Template) vcBuild(ctx buildCtx) (any, error) {
	if t.err != nil {
		return nil, ctx.fail(t.err)
	}
	return t.String(), nil
}

// literal is a pipe or generator argument as the template language writes it.
func literal(value any) (string, *BuildError) {
	switch v := value.(type) {
	case bool:
		if v {
			return "true", nil
		}
		return "false", nil
	case string:
		if strings.Contains(v, "'") {
			return "", misuse("a text argument cannot hold ' (there are no escapes): %s", v)
		}
		return "'" + v + "'", nil
	}
	built, err := buildReflected(value, buildCtx{sites: newSiteMap()})
	if err != nil {
		return "", misuse("%T is not a literal argument", value)
	}
	text, numErr := yamlout.Number(built)
	if numErr != nil {
		return "", misuse("%v is not a literal argument", value)
	}
	return text, nil
}

func pipeCall(name string, args []any) (string, *BuildError) {
	if len(args) == 0 {
		return name, nil
	}
	written := make([]string, len(args))
	for i, arg := range args {
		text, err := literal(arg)
		if err != nil {
			return "", err
		}
		written[i] = text
	}
	return name + "(" + strings.Join(written, ", ") + ")", nil
}

func ref(root, path string) Template {
	if path == "" {
		return Template{expr: root}
	}
	return Template{expr: root + "." + path}
}

// V is `${var.<name>}`.
func V(name string) Template { return ref("var", name) }

// Env is `${env.<name>}`.
func Env(name string) Template { return ref("env", name) }

// Secret is `${secret.<name>}`.
func Secret(name string) Template { return ref("secret", name) }

// Example is `${example.<column>}`, or the whole row when column is empty.
func Example(column string) Template { return ref("example", column) }

// Item is `${item.<path>}` inside a forEach, or the whole item when path is empty.
func Item(path string) Template { return ref("item", path) }

// Iteration is `${iteration.index}` or `${iteration.count}`.
func Iteration(key string) Template { return ref("iteration", key) }

// ToolValue is `${tool.<path>}` inside a tools entry: `name`, `id`, `args.<name>`, `turn`,
// `index` or `calls`.
func ToolValue(path string) Template { return ref("tool", path) }

// Step is `${step.<id>.<path>}`, or the whole step when path is empty.
func Step(id, path string) Template { return ref("step."+id, path) }

// Response is `${response.<path>}`.
func Response(path string) Template { return ref("response", path) }

// Request is `${request.<path>}`.
func Request(path string) Template { return ref("request", path) }

// RunValue is `${run.<key>}`: `id`, `startedAt` or `profiles`.
func RunValue(key string) Template { return ref("run", key) }

// Generator is `${generator.<id>}`.
func Generator(id string) Template { return ref("generator", id) }

// Dataset is `${dataset.<id>}`.
func Dataset(id string) Template { return ref("dataset", id) }

// Expr is a CEL value, `{$cel: …}`.
func Expr(cel string) Object { return Obj("$cel", cel) }

// FileValue is a file's content, `{$file: …}`.
func FileValue(path string) Object { return Obj("$file", path) }
