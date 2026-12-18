//! The flags of `vc import dataset` (D1470-D1473, D1495) and its `--dry-run`, which shows the
//! counts and the first rows, masked, instead of a diff.

use std::io::Write;

use clap::Args;
use vc_engine::{DatasetOptions, Engine, ImportRequest};

use crate::{Outcome, stdout};

/// What `vc import dataset` makes of the rows.
#[derive(Args, Default)]
pub struct DatasetArgs {
    /// `dataset`: the format, when the suffix does not say: `jsonl`, `json`, `csv`, `tsv`,
    /// `parquet` or `hf` (a Hugging Face dataset folder).
    #[arg(long, value_name = "FORMAT")]
    format: Option<String>,
    /// `dataset`: the project-relative `.jsonl` to write instead of `datasets/<name>.jsonl`.
    #[arg(long, value_name = "PATH")]
    out: Option<String>,
    /// `dataset`: a Hugging Face folder's config; its default one when left out.
    #[arg(long, value_name = "NAME")]
    config: Option<String>,
    /// `dataset`: a Hugging Face folder's split; `test` when left out.
    #[arg(long, value_name = "NAME")]
    split: Option<String>,
    /// `dataset`: a column from a dotted source path, as `to=from`; repeat for more.
    #[arg(long, value_name = "TO=FROM")]
    map: Vec<String>,
    /// `dataset`: only the rows whose cell, as text, is this value, as `column=value`; repeat
    /// for more, all of which must hold.
    #[arg(long = "where", value_name = "COLUMN=VALUE")]
    filters: Vec<String>,
    /// `dataset`: n rows drawn at random, in source order, with `--seed` or a fresh seed.
    #[arg(long, value_name = "N")]
    sample: Option<usize>,
    /// `dataset`: the seed `--sample` draws with.
    #[arg(long, value_name = "N")]
    seed: Option<u64>,
    /// `dataset`: only the first n rows.
    #[arg(long, value_name = "N")]
    limit: Option<usize>,
    /// `dataset`: only these columns, in this order; repeat for more.
    #[arg(long, value_name = "COLUMN")]
    keep: Vec<String>,
    /// `dataset`: a `tags` column made of this column's values, kebab-cased.
    #[arg(long, value_name = "COLUMN")]
    tags: Option<String>,
    /// `dataset`: the namespace put before each tag, as `<ns>-<value>`.
    #[arg(long, value_name = "NS")]
    tag_prefix: Option<String>,
    /// `dataset`: the licence the provenance note records when the card names none.
    #[arg(long, value_name = "TEXT")]
    licence: Option<String>,
    /// `dataset`: writes over a dataset file already there.
    #[arg(long)]
    replace: bool,
}

impl DatasetArgs {
    /// The options these flags give `kind`: some for `dataset`, none for another kind, which
    /// is refused when any of them is given.
    pub fn options(&self, kind: &str, name: Option<&String>) -> Result<Option<DatasetOptions>, Outcome> {
        if kind != "dataset" {
            return if self.given() { Err(only_for_datasets()) } else { Ok(None) };
        }
        Ok(Some(DatasetOptions {
            format: self.format.clone(),
            name: name.cloned(),
            out: self.out.clone(),
            map: pairs("--map", &self.map)?,
            filters: pairs("--where", &self.filters)?,
            sample: self.sample,
            seed: self.seed,
            limit: self.limit,
            tags: self.tags.clone(),
            tag_prefix: self.tag_prefix.clone(),
            keep: self.keep.clone(),
            config: self.config.clone(),
            split: self.split.clone(),
            licence: self.licence.clone(),
            replace: self.replace,
        }))
    }

    fn given(&self) -> bool {
        let texts = [&self.format, &self.out, &self.config, &self.split, &self.tags, &self.tag_prefix, &self.licence];
        let numbers = self.sample.is_some() || self.seed.is_some() || self.limit.is_some();
        let lists = !(self.map.is_empty() && self.filters.is_empty() && self.keep.is_empty());
        texts.iter().any(|text| text.is_some()) || numbers || lists || self.replace
    }
}

fn only_for_datasets() -> Outcome {
    let help = "`--format`, `--out`, `--config`, `--split`, `--map`, `--where`, `--sample`, `--seed`, `--limit`, \
                `--keep`, `--tags`, `--tag-prefix`, `--licence` and `--replace` go with `vc import dataset`";
    Outcome::Helped("a dataset flag was given to another kind of import".to_owned(), Some(help.to_owned()))
}

/// `--map` or `--where` pairs, each as its name and value.
type Pairs = Vec<(String, String)>;

/// Each `name=value` of `flag` as its name and value.
fn pairs(flag: &str, given: &[String]) -> Result<Pairs, Outcome> {
    given
        .iter()
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) if !name.trim().is_empty() => Ok((name.trim().to_owned(), value.to_owned())),
            _ => Err(Outcome::Helped(
                format!("`{flag} {pair}` is not `name=value`"),
                Some(format!("write `{flag} prompt=goal`")),
            )),
        })
        .collect()
}

/// `vc import dataset --dry-run`: the plan's lines and the first rows, masked; nothing is
/// written.
pub fn previewed(engine: &Engine, request: &ImportRequest) -> anyhow::Result<Outcome> {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let made = match runtime.block_on(engine.import(request)) {
        Ok(made) => made,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    let rows = runtime.block_on(engine.dataset_rows(&made));
    let mut out = stdout::out();
    for line in &made.titles {
        writeln!(out, "{line}")?;
    }
    writeln!(out, "  first rows:")?;
    for row in rows {
        writeln!(out, "    {row}")?;
    }
    Ok(Outcome::Done)
}
