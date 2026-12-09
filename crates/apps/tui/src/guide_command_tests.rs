use super::{Typed, editor, split, typed};

fn words(line: &str) -> Vec<String> {
    split(line).unwrap()
}

#[test]
fn words_split_on_spaces_and_quotes_keep_them_together() {
    assert_eq!(words("  run   users.crud#getsAda "), ["run", "users.crud#getsAda"]);
    assert_eq!(words("run --tag 'smoke test' \"a b\""), ["run", "--tag", "smoke test", "a b"]);
    assert_eq!(words("a'b c'd"), ["ab cd"], "quotes join the word around them");
    assert_eq!(words("''"), [""], "an empty quote is a word");
    assert_eq!(words(r#""say \"hi\" \\ \n""#), [r#"say "hi" \ \n"#], "\\ keeps only \" and \\ in double quotes");
    assert_eq!(words(r"a\ b \$x 'c\d'"), ["a b", "$x", r"c\d"], "nothing expands");
    assert_eq!(words(""), Vec::<String>::new());
}

#[test]
fn an_open_quote_or_trailing_backslash_is_refused() {
    assert_eq!(split("run 'x"), Err("a ' is left open".to_owned()));
    assert_eq!(split("run \"x"), Err("a \" is left open".to_owned()));
    assert_eq!(split("run x\\"), Err("a \\ ends the line".to_owned()));
}

#[test]
fn a_leading_vc_is_dropped_and_terminal_commands_are_refused() {
    let run = |words: &[&str]| Typed::Run(words.iter().map(|word| (*word).to_owned()).collect());
    assert_eq!(typed("vc run"), run(&["run"]));
    assert_eq!(typed("vibranium check --json"), run(&["check", "--json"]));
    assert_eq!(typed("run; rm -rf /"), run(&["run;", "rm", "-rf", "/"]), "no shell: `;` is just text");
    for command in ["guide", "ui", "tui", "mcp", "watch", "demo start", "vc demo", "mock", "vc mock --port 7422"] {
        let Typed::Refused(why) = typed(command) else { panic!("{command} is refused") };
        assert!(why.contains("takes over the terminal"), "{why}");
    }
    assert!(matches!(typed("vc"), Typed::Refused(_)));
    assert!(matches!(typed("run 'x"), Typed::Refused(_)));
}

#[test]
fn the_editor_comes_from_visual_or_editor_and_opens_at_the_line_when_it_can() {
    let words = |chosen, line| editor(chosen, "a b.yaml", line).unwrap();
    assert_eq!(words(Some("/usr/bin/nvim"), Some(4)), ["/usr/bin/nvim", "+4", "a b.yaml"]);
    assert_eq!(words(Some("code -w"), Some(4)), ["code", "-w", "a b.yaml"], "an editor not known to take +line");
    assert_eq!(words(Some("vim"), None), ["vim", "a b.yaml"]);
    let fallback = if cfg!(windows) { "notepad" } else { "vi" };
    assert_eq!(words(Some("  "), None), [fallback, "a b.yaml"], "an empty one is no choice");
    assert_eq!(words(None, None), [fallback, "a b.yaml"]);
    assert!(editor(Some("'vim"), "a", None).is_err());
}
