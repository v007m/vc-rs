//! What a written value reads, found in its text before it is parsed: a copy (D1758) and the
//! Scratch Pad's secrets (D1760) ask which vars or secrets a file uses without compiling it.

/// The names `text` reads under the root `root` in its `${…}` templates, once each.
///
/// They come in the order first read: `Bearer ${secret.TOKEN}` reads `TOKEN` under `secret`,
/// `${var.base}/${var.id | upper}` reads `base` and `id` under `var`, and `${var.admin.userId}`
/// reads `admin`. Text outside `${…}` reads nothing.
#[must_use]
pub fn template_reads(text: &str, root: &str) -> Vec<String> {
    let mut names = Vec::new();
    for template in text.split("${").skip(1) {
        let inside = template.split('}').next().unwrap_or_default();
        for name in reads_in(inside, root) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// The names one template's text reads under `root`.
fn reads_in(inside: &str, root: &str) -> Vec<String> {
    let prefix = format!("{root}.");
    let starts = inside.match_indices(&prefix).filter(|(at, _)| starts_word(inside, *at));
    let tails = starts.map(|(at, _)| inside.get(at + prefix.len()..).unwrap_or_default());
    tails
        .map(|tail| tail.chars().take_while(|c| word(*c)).collect::<String>())
        .filter(|name| !name.is_empty())
        .collect()
}

/// Whether a root at `at` of `text` starts a word, so `myvar.x` and `a.var.x` read no `var`.
fn starts_word(text: &str, at: usize) -> bool {
    text.get(..at).and_then(|before| before.chars().next_back()).is_none_or(|c| !word(c) && c != '.')
}

const fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::template_reads;

    #[test]
    fn reads_each_name_under_a_root_once_in_the_order_first_read() {
        let text = "Bearer ${secret.TOKEN} ${ secret.KEY | trim } ${secret.TOKEN}";
        assert_eq!(template_reads(text, "secret"), ["TOKEN", "KEY"]);
        let url = "${var.base}/${var.id | upper}/${var.admin.userId}?q=${default(var.q_1, 'x')}";
        assert_eq!(template_reads(url, "var"), ["base", "id", "admin", "q_1"]);
    }

    #[test]
    fn text_outside_a_template_and_other_roots_read_nothing() {
        assert_eq!(template_reads("secret.TOKEN and var.x", "secret"), Vec::<String>::new());
        assert_eq!(template_reads("${myvar.x} ${a.var.y} ${var.} ${env.var}", "var"), Vec::<String>::new());
        assert_eq!(template_reads("${secret.A", "secret"), ["A"], "an unclosed template still reads");
        assert_eq!(template_reads("", "var"), Vec::<String>::new());
    }
}
