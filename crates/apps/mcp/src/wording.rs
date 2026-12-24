//! The engine's hints in an agent's words. The engine words its help for the command line
//! (`--var name=…`, `vc list tests`); an agent calls tools instead, so the hints it reads name
//! the tool and the argument that do the same (D1633).

use std::fmt::Write as _;

/// A CLI command in the engine's help, and the tool an agent uses for it.
const COMMANDS: [(&str, &str); 1] = [("`vc list tests`", "`list_definitions`")];

/// The flag that gives a call a var, as the engine's help quotes it.
const VAR_FLAG: &str = "`--var ";

/// `text` with each CLI command named by its tool and each `--var name=…` written as the
/// `vars` argument: `` `vars: {"name": …}` ``.
#[must_use]
pub fn for_agent(text: &str) -> String {
    let named = COMMANDS.iter().fold(text.to_owned(), |text, (cli, tool)| text.replace(cli, tool));
    let mut out = String::with_capacity(named.len());
    let mut rest = named.as_str();
    while let Some((before, flag)) = rest.split_once(VAR_FLAG) {
        out.push_str(before);
        let Some((name, after)) =
            flag.split_once('`').and_then(|(inner, after)| Some((inner.split_once('=')?.0, after)))
        else {
            out.push_str(VAR_FLAG);
            rest = flag;
            continue;
        };
        let _ = write!(out, "`vars: {{\"{name}\": …}}`");
        rest = after;
    }
    out.push_str(rest);
    out
}

/// An engine help for a tool's refusal, in an agent's words: `None` when it gives a var with
/// `--var` and the tool takes no `vars`, since no argument of that tool can do it (D1645).
#[must_use]
pub fn refusal_help(text: &str, takes_vars: bool) -> Option<String> {
    (takes_vars || !text.contains(VAR_FLAG)).then(|| for_agent(text))
}

/// Each line of `lines` in an agent's words.
#[must_use]
pub fn lines(lines: &[String]) -> Vec<String> {
    lines.iter().map(|line| for_agent(line)).collect()
}

/// A call's printed text with its `= help:` lines in an agent's words; the rest, which holds
/// the response body, as it came.
#[must_use]
pub fn call_text(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| if line.trim_start().starts_with("= help:") { for_agent(line) } else { line.to_owned() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{call_text, for_agent, refusal_help};

    #[test]
    fn names_the_tool_and_the_argument_an_agent_uses() {
        assert_eq!(
            for_agent("`vc list tests` lists the tests and their tags"),
            "`list_definitions` lists the tests and their tags"
        );
        assert_eq!(for_agent("give it with `--var userId=…`"), "give it with `vars: {\"userId\": …}`");
        assert_eq!(
            for_agent("`vars.a` is overridden by the test `t`; `--var a=<value>` wins, so does `--var b=1`"),
            "`vars.a` is overridden by the test `t`; `vars: {\"a\": …}` wins, so does `vars: {\"b\": …}`"
        );
        assert_eq!(for_agent("a `--var` flag"), "a `--var` flag", "no name: left as it is");
        assert_eq!(for_agent("no hint here"), "no hint here");
    }

    #[test]
    fn a_refusal_without_vars_drops_a_var_hint_and_keeps_the_rest() {
        let var = "give it with `--var userId=…`";
        assert_eq!(refusal_help(var, true).as_deref(), Some("give it with `vars: {\"userId\": …}`"));
        assert_eq!(refusal_help(var, false), None);
        let list = "`vc list tests` lists the tests and their tags";
        assert_eq!(refusal_help(list, false).as_deref(), Some("`list_definitions` lists the tests and their tags"));
    }

    #[test]
    fn a_call_keeps_its_body_and_rewords_its_help() {
        let text =
            "200 OK\n{\"note\": \"`--var x=1`\"}\n✕ `var.userId` is not set\n  = help: give it with `--var userId=…`\n";
        let shown = call_text(text);
        assert!(shown.contains("{\"note\": \"`--var x=1`\"}"), "{shown}");
        assert!(shown.ends_with("  = help: give it with `vars: {\"userId\": …}`\n"), "{shown}");
    }
}
