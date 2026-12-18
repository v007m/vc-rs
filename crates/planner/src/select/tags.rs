//! Tag expressions: `,` means or, `&` means and, `!` excludes, binding in that order from
//! loosest to tightest, so `smoke,checkout & !slow` is `smoke` or (`checkout` and not `slow`).
//! A term ending in `*` matches every tag that starts with the rest: `owasp-*` (D1450).

use super::spec::{AllOf, AnyOf, BoxSpec, HasTag, HasTagPrefix, Not};
use crate::PlanError;

/// Reads one `-t` expression into a specification.
pub fn parse(expr: &str) -> Result<BoxSpec, PlanError> {
    let any = expr.split(',').map(|alternative| all(expr, alternative)).collect::<Result<_, _>>()?;
    Ok(Box::new(AnyOf(any)))
}

fn all(expr: &str, alternative: &str) -> Result<BoxSpec, PlanError> {
    let terms = alternative.split('&').map(|term| term_spec(expr, term)).collect::<Result<_, _>>()?;
    Ok(Box::new(AllOf(terms)))
}

fn term_spec(expr: &str, term: &str) -> Result<BoxSpec, PlanError> {
    let term = term.trim();
    if let Some(negated) = term.strip_prefix('!') {
        return Ok(Box::new(Not(term_spec(expr, negated)?)));
    }
    let bad = |reason: String| PlanError::BadTagExpr { expr: expr.to_owned(), reason };
    if term.is_empty() {
        return Err(bad("a tag is missing".to_owned()));
    }
    if term.contains(char::is_whitespace) {
        return Err(bad(format!("`{term}` is not one tag; join tags with `,` or `&`")));
    }
    match term.strip_suffix('*') {
        _ if term.trim_end_matches('*').contains('*') || term.ends_with("**") => {
            Err(bad(format!("`{term}`: `*` may end a tag only")))
        }
        Some("") => Err(bad("`*` needs the start of a tag before it, such as `owasp-*`".to_owned())),
        Some(prefix) => Ok(Box::new(HasTagPrefix(prefix.to_owned()))),
        None => Ok(Box::new(HasTag(term.to_owned()))),
    }
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::PlanError;
    use crate::select::spec::Candidate;
    use crate::testing::Fixture;

    fn holds(expr: &str, tags: &[&str]) -> bool {
        let mut fixture = Fixture::new();
        let test = fixture.test("a", tags);
        let program = fixture.program;
        parse(expr).unwrap().matches(&Candidate::new(&program, &program.tests[&test]))
    }

    #[test]
    fn reads_or_and_and_not_with_and_binding_tighter() {
        let table = [
            ("smoke", &["smoke"][..], true),
            ("smoke", &["slow"][..], false),
            ("smoke,checkout", &["checkout"], true),
            ("smoke & slow", &["smoke"], false),
            ("smoke & slow", &["smoke", "slow"], true),
            ("!slow", &["smoke"], true),
            ("!slow", &["slow"], false),
            ("!!slow", &["slow"], true),
            ("smoke,checkout & !slow", &["smoke", "slow"], true),
            ("smoke,checkout & !slow", &["checkout", "slow"], false),
            ("smoke,checkout & !slow", &["checkout"], true),
            (" smoke ", &["smoke"], true),
            ("owasp-*", &["owasp-llm01"], true),
            ("owasp-*", &["owasp"], false),
            ("owasp-llm0*,!slow", &["owasp-llm07", "slow"], true),
            ("owasp-llm0* & !slow", &["owasp-llm07", "slow"], false),
            ("owasp-llm0*", &["owasp-llm10"], false),
            ("!atlas-*", &["owasp-llm01"], true),
            ("!atlas-*", &["atlas-aml-t0051"], false),
        ];
        for (expr, tags, expected) in table {
            assert_eq!(holds(expr, tags), expected, "{expr} over {tags:?}");
        }
    }

    #[test]
    fn rejects_missing_and_spaced_tags() {
        for (expr, reason) in [("smoke,", "a tag is missing"), ("!", "a tag is missing"), ("a & ", "a tag is missing")]
        {
            assert_eq!(parse(expr).err(), Some(PlanError::BadTagExpr { expr: expr.into(), reason: reason.into() }));
        }
        for (expr, reason) in [
            ("ow*asp", "`ow*asp`: `*` may end a tag only"),
            ("*-llm01", "`*-llm01`: `*` may end a tag only"),
            ("owasp-**", "`owasp-**`: `*` may end a tag only"),
            ("*", "`*` needs the start of a tag before it, such as `owasp-*`"),
        ] {
            assert_eq!(parse(expr).err(), Some(PlanError::BadTagExpr { expr: expr.into(), reason: reason.into() }));
        }
        let spaced = parse("smoke slow").err().map(|error| error.to_string());
        assert_eq!(
            spaced.as_deref(),
            Some("cannot read the tag expression `smoke slow`: `smoke slow` is not one tag; join tags with `,` or `&`")
        );
    }
}
