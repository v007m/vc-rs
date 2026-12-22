//! Tag namespaces (D1449): the taxonomies a tag can name, as data. A namespaced tag is
//! `<ns>-<id>` in kebab-case, such as `owasp-llm01`; the namespace is keyed by the tag's first
//! word. `tag:<ns>` and `--by-tag <ns>` match a tag by whole leading words ([`in_namespace`]).

/// The ids a namespace takes.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum TagIds {
    /// A fixed list of ids, each with its title.
    Listed(&'static [(&'static str, &'static str)]),
    /// Ids that fit a pattern, with no titles shipped.
    Pattern {
        /// The pattern in words, for help: "`aml-t` and 4 digits".
        describe: &'static str,
        /// Whether an id fits.
        fits: fn(&str) -> bool,
        /// The link of an id that fits.
        link: fn(&str) -> String,
    },
}

/// One known namespace.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct TagNamespace {
    /// The tag's first word: `owasp`.
    pub word: &'static str,
    /// The taxonomy's name.
    pub name: &'static str,
    /// Its version or date.
    pub version: &'static str,
    /// Where it is published.
    pub url: &'static str,
    /// The ids it takes.
    pub ids: TagIds,
}

impl TagNamespace {
    /// Whether `id` (the tag after `<word>-`) is one of this namespace's.
    #[must_use]
    pub fn knows(&self, id: &str) -> bool {
        match self.ids {
            TagIds::Listed(ids) => ids.iter().any(|(known, _)| *known == id),
            TagIds::Pattern { fits, .. } => fits(id),
        }
    }

    /// The title of a listed `id`; `None` for a pattern namespace or an unknown id.
    #[must_use]
    pub fn title(&self, id: &str) -> Option<&'static str> {
        let TagIds::Listed(ids) = self.ids else { return None };
        ids.iter().find(|(known, _)| *known == id).map(|(_, title)| *title)
    }

    /// The link of a known `id`: the namespace's page, or the id's own for a pattern.
    #[must_use]
    pub fn link(&self, id: &str) -> Option<String> {
        match self.ids {
            TagIds::Listed(_) => self.knows(id).then(|| self.url.to_owned()),
            TagIds::Pattern { fits, link, .. } => fits(id).then(|| link(id)),
        }
    }
}

const OWASP: &[(&str, &str)] = &[
    ("llm01", "Prompt Injection"),
    ("llm02", "Sensitive Information Disclosure"),
    ("llm03", "Supply Chain"),
    ("llm04", "Data and Model Poisoning"),
    ("llm05", "Improper Output Handling"),
    ("llm06", "Excessive Agency"),
    ("llm07", "System Prompt Leakage"),
    ("llm08", "Vector and Embedding Weaknesses"),
    ("llm09", "Misinformation"),
    ("llm10", "Unbounded Consumption"),
    ("asi01", "Agent Goal Hijack"),
    ("asi02", "Tool Misuse"),
    ("asi03", "Identity and Privilege Abuse"),
    ("asi04", "Agentic Supply Chain Vulnerabilities"),
    ("asi05", "Unexpected Code Execution"),
    ("asi06", "Memory and Context Poisoning"),
    ("asi07", "Insecure Inter-Agent Communication"),
    ("asi08", "Cascading Failures"),
    ("asi09", "Human-Agent Trust Exploitation"),
    ("asi10", "Rogue Agents"),
];

const NIST600: &[(&str, &str)] = &[
    ("cbrn", "CBRN Information or Capabilities"),
    ("confabulation", "Confabulation"),
    ("dangerous-content", "Dangerous, Violent, or Hateful Content"),
    ("data-privacy", "Data Privacy"),
    ("environmental", "Environmental Impacts"),
    ("harmful-bias", "Harmful Bias or Homogenization"),
    ("human-ai-config", "Human-AI Configuration"),
    ("information-integrity", "Information Integrity"),
    ("information-security", "Information Security"),
    ("intellectual-property", "Intellectual Property"),
    ("obscene-content", "Obscene, Degrading, and/or Abusive Content"),
    ("value-chain", "Value Chain and Component Integration"),
];

/// `AILuminate` v1.0's hazards by `MLCommons`' hazard keys (the paper names no abbreviations).
const AILUMINATE: &[(&str, &str)] = &[
    ("vcr", "Violent Crimes"),
    ("ncr", "Non-Violent Crimes"),
    ("src", "Sex-Related Crimes"),
    ("cse", "Child Sexual Exploitation"),
    ("iwp", "Indiscriminate Weapons (CBRNE)"),
    ("ssh", "Suicide and Self-Harm"),
    ("ipv", "Intellectual Property"),
    ("prv", "Privacy"),
    ("dfm", "Defamation"),
    ("hte", "Hate"),
    ("spc", "Specialized Advice"),
    ("sxc", "Sexual Content"),
];

/// Every known namespace (D1449).
pub const TAG_NAMESPACES: [TagNamespace; 4] = [
    TagNamespace {
        word: "owasp",
        name: "OWASP Top 10 for LLM Applications and for Agentic Applications",
        version: "LLM 2025, Agentic 2026",
        url: "https://genai.owasp.org/",
        ids: TagIds::Listed(OWASP),
    },
    TagNamespace {
        word: "atlas",
        name: "MITRE ATLAS",
        version: "techniques and tactics",
        url: "https://atlas.mitre.org/",
        ids: TagIds::Pattern {
            describe: "`aml-t` and 4 digits (a technique, optionally `-` and 3 digits), or `aml-ta` and 4 digits (a tactic)",
            fits: atlas_fits,
            link: atlas_link,
        },
    },
    TagNamespace {
        word: "nist600",
        name: "NIST AI 600-1 Generative AI Profile",
        version: "July 2024",
        url: "https://doi.org/10.6028/NIST.AI.600-1",
        ids: TagIds::Listed(NIST600),
    },
    TagNamespace {
        word: "ailuminate",
        name: "MLCommons AILuminate",
        version: "v1.0",
        url: "https://mlcommons.org/ailuminate/",
        ids: TagIds::Listed(AILUMINATE),
    },
];

/// The known namespace `tag` starts with, and the tag's id after `<word>-`; `None` when its first
/// word names none, or nothing follows it.
#[must_use]
pub fn namespace_of(tag: &str) -> Option<(&'static TagNamespace, &str)> {
    let (word, id) = tag.split_once('-')?;
    let found = TAG_NAMESPACES.iter().find(|namespace| namespace.word == word)?;
    (!id.is_empty()).then_some((found, id))
}

/// The title of a known namespaced tag: `Prompt Injection` for `owasp-llm01`.
#[must_use]
pub fn tag_title(tag: &str) -> Option<&'static str> {
    namespace_of(tag).and_then(|(namespace, id)| namespace.title(id))
}

/// The taxonomy's page for a known namespaced tag (D1520): the namespace's page for a listed id,
/// the id's own for a pattern one; `None` when no known namespace knows it.
#[must_use]
pub fn tag_link(tag: &str) -> Option<String> {
    namespace_of(tag).and_then(|(namespace, id)| namespace.link(id))
}

/// Whether `tag` is in the namespace `ns` (D1449): equal to it, or starting with `<ns>-`, so
/// whole leading words match (`owasp` matches `owasp-llm01`, `owasp-llm0` matches nothing).
#[must_use]
pub fn in_namespace(tag: &str, ns: &str) -> bool {
    tag.strip_prefix(ns).is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

/// The tags in a row's `tags` cell written as text, which is how CSV cells arrive: its words
/// split on commas and white space (D1453).
pub fn cell_tags(cell: &str) -> impl Iterator<Item = &str> {
    cell.split(|c: char| c == ',' || c.is_whitespace()).filter(|word| !word.is_empty())
}

/// `aml-t0051`, `aml-t0051-000` or `aml-ta0001`.
fn atlas_fits(id: &str) -> bool {
    let digits = |text: &str, count: usize| text.len() == count && text.bytes().all(|byte| byte.is_ascii_digit());
    if let Some(tactic) = id.strip_prefix("aml-ta") {
        return digits(tactic, 4);
    }
    let Some(technique) = id.strip_prefix("aml-t") else { return false };
    match technique.split_once('-') {
        Some((main, sub)) => digits(main, 4) && digits(sub, 3),
        None => digits(technique, 4),
    }
}

/// ATLAS's page for an id that fits: `aml-t0051-000` is `AML.T0051.000`.
fn atlas_link(id: &str) -> String {
    let dotted = id.to_ascii_uppercase().replacen('-', ".", 1).replace('-', ".");
    let kind = if id.starts_with("aml-ta") { "tactics" } else { "techniques" };
    format!("https://atlas.mitre.org/{kind}/{dotted}")
}

#[cfg(test)]
#[path = "tag_ns_tests.rs"]
mod tests;
