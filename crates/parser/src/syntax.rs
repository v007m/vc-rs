use vc_model::SourcePath;

/// The language a file is written in, which picks its reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Syntax {
    /// YAML 1.2: every definition file, and any file without a known suffix.
    Yaml,
    /// JSON (RFC 8259), read strictly by its own reader (D148).
    Json,
    /// CSV with a header row: a dataset (D173), read as a list of maps whose cells are text.
    Csv,
    /// JSON Lines: a dataset (D1469), one JSON object per line, read strictly as JSON is, as a
    /// list of maps.
    Jsonl,
}

/// File-name suffixes with a syntax other than YAML.
const SUFFIXES: [(&str, Syntax); 3] = [(".json", Syntax::Json), (".csv", Syntax::Csv), (".jsonl", Syntax::Jsonl)];

impl Syntax {
    /// The syntax of the file at `path`, from its suffix: `.json` is JSON, `.csv` CSV, `.jsonl`
    /// JSON Lines, anything else YAML.
    ///
    /// ```
    /// use vc_model::SourcePath;
    /// use vc_parser::Syntax;
    ///
    /// assert_eq!(Syntax::of(&SourcePath::new("schemas/user.json").unwrap()), Syntax::Json);
    /// assert_eq!(Syntax::of(&SourcePath::new("datasets/cities.csv").unwrap()), Syntax::Csv);
    /// assert_eq!(Syntax::of(&SourcePath::new("datasets/questions.jsonl").unwrap()), Syntax::Jsonl);
    /// assert_eq!(Syntax::of(&SourcePath::new("services/users/users.api.yaml").unwrap()), Syntax::Yaml);
    /// ```
    #[must_use]
    pub fn of(path: &SourcePath) -> Self {
        let name = path.file_name();
        SUFFIXES.iter().find(|(suffix, _)| name.ends_with(suffix)).map_or(Self::Yaml, |&(_, syntax)| syntax)
    }

    /// Whether values are written as JSON writes them: JSON and JSON Lines.
    #[must_use]
    pub const fn is_json(self) -> bool {
        matches!(self, Self::Json | Self::Jsonl)
    }
}
