package vc

// Summary is a test's run-level reducers over its scores and calls (D1300), written as YAML
// writes them. A gate is a Matcher, Is.Gte("90%"); nil and zero fields are left out, and Scores
// are written in key order.
type Summary struct {
	Scores        map[string]SummaryEntry
	Overall       *OverallEntry
	Cluster       string
	Baseline      Valueish // CellBaseline(…) or TestBaseline(…)
	Cost          Valueish
	P50           Valueish
	P90           Valueish
	P95           Valueish
	P99           Valueish
	Max           Valueish
	FirstTokenP50 Valueish
	FirstTokenP95 Valueish
	FirstTokenP99 Valueish
	PerTokenP95   Valueish
}

func (s Summary) vcBuild(ctx buildCtx) (any, error) {
	var scores any = unset{}
	if len(s.Scores) > 0 {
		scores = s.Scores
	}
	var overall any = unset{}
	if s.Overall != nil {
		overall = *s.Overall
	}
	return Obj("scores", scores, "overall", overall, "cluster", optional(s.Cluster),
		"baseline", orUnset(s.Baseline), "cost", orUnset(s.Cost), "p50", orUnset(s.P50),
		"p90", orUnset(s.P90), "p95", orUnset(s.P95), "p99", orUnset(s.P99), "max", orUnset(s.Max),
		"firstTokenP50", orUnset(s.FirstTokenP50), "firstTokenP95", orUnset(s.FirstTokenP95),
		"firstTokenP99", orUnset(s.FirstTokenP99), "perTokenP95", orUnset(s.PerTokenP95)).vcBuild(ctx)
}

// OverallEntry is `overall`: each instance's weighted mean of the entries (D1311).
type OverallEntry struct {
	Mean     Valueish
	PassRate Valueish
	CI       int // 80, 90, 95 or 99
	Diff     Valueish
	Excluded Valueish
}

func (o OverallEntry) vcBuild(ctx buildCtx) (any, error) {
	return Obj("mean", orUnset(o.Mean), "passRate", orUnset(o.PassRate), "ci", optional(o.CI),
		"diff", orUnset(o.Diff), "excluded", orUnset(o.Excluded)).vcBuild(ctx)
}

// SummaryEntry is one `summary.scores` entry: every key measures, and a gate on it also judges.
type SummaryEntry struct {
	Mean     Valueish
	PassRate Valueish
	CI       int
	Diff     Valueish
	Excluded Valueish
	K        int
	PassAny  Valueish
	PassAll  Valueish
	// GroupBy is an example column whose values make the groups, or `tag:<ns>`.
	GroupBy       string
	GroupBaseline Valueish
	Gap           Valueish
	WorstGroup    Valueish
	Entropy       Valueish
	Distribution  *Distribution
	Labels        string
	TPR           Valueish
	TNR           Valueish
	Kappa         Valueish
}

func (e SummaryEntry) vcBuild(ctx buildCtx) (any, error) {
	var distribution any = unset{}
	if e.Distribution != nil {
		distribution = *e.Distribution
	}
	return Obj("mean", orUnset(e.Mean), "passRate", orUnset(e.PassRate), "ci", optional(e.CI),
		"diff", orUnset(e.Diff), "excluded", orUnset(e.Excluded), "k", optional(e.K),
		"passAny", orUnset(e.PassAny), "passAll", orUnset(e.PassAll), "groupBy", optional(e.GroupBy),
		"groupBaseline", orUnset(e.GroupBaseline), "gap", orUnset(e.Gap), "worstGroup", orUnset(e.WorstGroup),
		"entropy", orUnset(e.Entropy), "distribution", distribution, "labels", optional(e.Labels),
		"tpr", orUnset(e.TPR), "tnr", orUnset(e.TNR), "kappa", orUnset(e.Kappa)).vcBuild(ctx)
}

// Distribution is each category's share; with a Reference summing to 1, Distance gates the total
// variation.
type Distribution struct {
	Reference map[string]float64
	Distance  Valueish
}

func (d Distribution) vcBuild(ctx buildCtx) (any, error) {
	var reference any = unset{}
	if len(d.Reference) > 0 {
		reference = d.Reference
	}
	return Obj("reference", reference, "distance", orUnset(d.Distance)).vcBuild(ctx)
}

// CellBaseline is a cell of the test's matrix to compare with (D1310): the named vars replaced,
// the rest from the cell compared.
func CellBaseline(cell Valueish) Object { return Obj("cell", cell) }

// TestBaseline is another test over the same rows to compare with, by its ID.
func TestBaseline(testID string) Object { return Obj("test", testID) }
