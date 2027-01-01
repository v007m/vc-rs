package vc

// LoadFileBuilder is a *.load.yaml file: existing tests as a traffic mix.
type LoadFileBuilder struct {
	fileKeys[LoadFileBuilder]
}

func loadFileOf(n node) LoadFileBuilder {
	return LoadFileBuilder{fileKeys[LoadFileBuilder]{base: base[LoadFileBuilder]{n: n, make: loadFileOf}, kind: LoadKind}}
}

// LoadFile is a load file, named name unless it is empty.
func LoadFile(name string) LoadFileBuilder { return loadFileOf(startFile(name)) }

// Build is the file's tree with the call site of each node, or the first *BuildError.
func (f LoadFileBuilder) Build() (BuiltFile, error) { return build(f, newCallbackRegistry()) }

// Mix adds tests and their weights, Obj("test", "users.crud#listsUsers", "weight", 3).
func (f LoadFileBuilder) Mix(entries ...Valueish) LoadFileBuilder {
	return f.set("mix", entries, appendIt)
}

// Stages adds stages, Obj("duration", "30s", "users", 10).
func (f LoadFileBuilder) Stages(stages ...Valueish) LoadFileBuilder {
	return f.set("stages", stages, appendIt)
}

// ThinkTime is the pause between iterations: a duration, or Obj("min", …, "max", …).
func (f LoadFileBuilder) ThinkTime(time Valueish) LoadFileBuilder {
	return f.set("thinkTime", time, replaceIt)
}

// Expect is "all" to evaluate every test's expect, or "api" (the default) for only the apis'.
func (f LoadFileBuilder) Expect(scope string) LoadFileBuilder {
	return f.set("expect", scope, replaceIt)
}

// Thresholds merges matchers on the scenario's metrics: Thresholds(Obj("p95", Is.Lt("300ms"))).
func (f LoadFileBuilder) Thresholds(thresholds Valueish) LoadFileBuilder {
	return f.set("thresholds", thresholds, mergeIt)
}

// AbortOn adds metrics whose breach stops the run early.
func (f LoadFileBuilder) AbortOn(metrics ...string) LoadFileBuilder {
	return f.set("abortOn", listOf(metrics), appendIt)
}
