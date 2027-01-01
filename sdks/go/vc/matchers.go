package vc

// Matcher is one or more operators on a value, such as `{$gt: 0}`.
type Matcher struct {
	ops Object
}

// And is both matchers' operators on the same value; the other's win where both have one.
func (m Matcher) And(other Matcher) Matcher {
	merged, _ := mergedMaps(m.ops, other.ops)
	return Matcher{ops: merged.(Object)}
}

func (m Matcher) vcBuild(ctx buildCtx) (any, error) {
	return m.ops.vcBuild(ctx)
}

func op(name string, value any) Matcher {
	return Matcher{ops: Obj("$"+name, value)}
}

// matchable is everything a matcher can say; apply decides what a matcher becomes: itself for
// Is, a check for a Subject.
type matchable[R any] struct {
	apply func(Matcher) R
}

// Matches is the matcher as given.
func (m matchable[R]) Matches(matcher Matcher) R { return m.apply(matcher) }

// Eq is `$eq`.
func (m matchable[R]) Eq(value Valueish) R { return m.apply(op("eq", value)) }

// Ne is `$ne`.
func (m matchable[R]) Ne(value Valueish) R { return m.apply(op("ne", value)) }

// Gt is `$gt`: a number, or a duration such as "300ms".
func (m matchable[R]) Gt(value Valueish) R { return m.apply(op("gt", value)) }

// Gte is `$gte`.
func (m matchable[R]) Gte(value Valueish) R { return m.apply(op("gte", value)) }

// Lt is `$lt`.
func (m matchable[R]) Lt(value Valueish) R { return m.apply(op("lt", value)) }

// Lte is `$lte`.
func (m matchable[R]) Lte(value Valueish) R { return m.apply(op("lte", value)) }

// Between is `$between: [low, high]`.
func (m matchable[R]) Between(low, high Valueish) R { return m.apply(op("between", []any{low, high})) }

// In is `$in`.
func (m matchable[R]) In(values ...Valueish) R { return m.apply(op("in", values)) }

// NotIn is `$notIn`.
func (m matchable[R]) NotIn(values ...Valueish) R { return m.apply(op("notIn", values)) }

// Type is `$type`: string, number, integer, boolean, object, array or null.
func (m matchable[R]) Type(jsonType string) R { return m.apply(op("type", jsonType)) }

// Exists is `$exists: true`.
func (m matchable[R]) Exists() R { return m.apply(op("exists", true)) }

// Absent is `$exists: false`.
func (m matchable[R]) Absent() R { return m.apply(op("exists", false)) }

// Empty is `$empty: true`.
func (m matchable[R]) Empty() R { return m.apply(op("empty", true)) }

// NotEmpty is `$empty: false`.
func (m matchable[R]) NotEmpty() R { return m.apply(op("empty", false)) }

// Length is `$length`: a number or a Matcher.
func (m matchable[R]) Length(length Valueish) R { return m.apply(op("length", length)) }

// Contains is `$contains`.
func (m matchable[R]) Contains(value Valueish) R { return m.apply(op("contains", value)) }

// StartsWith is `$startsWith`.
func (m matchable[R]) StartsWith(prefix string) R { return m.apply(op("startsWith", prefix)) }

// EndsWith is `$endsWith`.
func (m matchable[R]) EndsWith(suffix string) R { return m.apply(op("endsWith", suffix)) }

// Regex is `$regex`, in the engine's regular expression syntax.
func (m matchable[R]) Regex(pattern string) R { return m.apply(op("regex", pattern)) }

// Format is `$format`: email, uuid, uri, date, dateTime or ipv4.
func (m matchable[R]) Format(format string) R { return m.apply(op("format", format)) }

// Every is `$every`: each item of a list matches.
func (m matchable[R]) Every(matcher Matcher) R { return m.apply(op("every", matcher)) }

// Some is `$some`: at least one item matches.
func (m matchable[R]) Some(matcher Matcher) R { return m.apply(op("some", matcher)) }

// None is `$none`: no item matches.
func (m matchable[R]) None(matcher Matcher) R { return m.apply(op("none", matcher)) }

// Not is `$not`.
func (m matchable[R]) Not(matcher Matcher) R { return m.apply(op("not", matcher)) }

// AllOf is `$allOf`.
func (m matchable[R]) AllOf(matchers ...Matcher) R { return m.apply(op("allOf", matchers)) }

// AnyOf is `$anyOf`.
func (m matchable[R]) AnyOf(matchers ...Matcher) R { return m.apply(op("anyOf", matchers)) }

// Matchers makes matchers on their own: Is.Gt(0), Is.Type("string").And(Is.Length(3)).
type Matchers struct {
	matchable[Matcher]
}

// Is makes matchers on their own.
var Is = Matchers{matchable[Matcher]{apply: func(m Matcher) Matcher { return m }}}
