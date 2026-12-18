//! A local Hugging Face dataset folder (D1470, D1495), as `huggingface-cli download --repo-type
//! dataset --local-dir` or `git clone` leaves it: its card's front matter (licence, gated terms,
//! `configs`) and, without `configs`, the Hub's file-name rule for splits.

use globset::{GlobBuilder, GlobSetBuilder};
use serde_json::Value;
use vc_interfaces::DatasetOptions;

/// The suffixes of the data files a folder's splits are made of.
const DATA: [&str; 7] = ["jsonl", "ndjson", "json", "csv", "tsv", "parquet", "arrow"];

/// Each split the Hub's file-name rule knows, with the words that name it.
const SPLITS: [(&str, &[&str]); 3] = [
    ("train", &["train", "training"]),
    ("validation", &["validation", "valid", "val", "dev"]),
    ("test", &["test", "testing", "eval", "evaluation"]),
];

/// What a dataset card's front matter says.
#[derive(Debug, Default)]
pub struct Card {
    /// `license` (a text or a list), with `license_name` and `license_link`.
    pub licence: Option<String>,
    /// `extra_gated_prompt`: the terms the Hub asks users to accept.
    pub gated: Option<String>,
    configs: Vec<Config>,
}

/// One of `configs`: its name, whether it is the default, and each split's file globs.
#[derive(Debug)]
struct Config {
    name: String,
    default: bool,
    splits: Vec<(String, Vec<String>)>,
}

/// The config and split picked, the files they read in path order, and the card.
#[derive(Debug)]
pub struct Picked {
    pub config: String,
    pub split: String,
    pub files: Vec<String>,
    pub card: Card,
}

/// The YAML between a `README.md`'s opening `---` line and the next.
pub fn front_matter(readme: &str) -> Option<&str> {
    let rest = readme.trim_start_matches('\u{feff}').strip_prefix("---")?;
    let rest = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix('\n'))?;
    let end = rest.find("\n---")?;
    rest.get(..end)
}

impl Card {
    /// The card that front matter, decoded, gives.
    pub fn of(front: &Value) -> Self {
        let text = |key: &str| front.get(key).and_then(Value::as_str).map(str::to_owned);
        let licence = front.get("license").and_then(|found| match found {
            Value::Array(items) => Some(items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")),
            other => other.as_str().map(str::to_owned),
        });
        let named = [text("license_name"), text("license_link")].into_iter().flatten().collect::<Vec<_>>();
        let licence = match (licence, named.is_empty()) {
            (Some(licence), false) => Some(format!("{licence} ({})", named.join(", "))),
            (licence, _) => licence,
        };
        let configs = front.get("configs").and_then(Value::as_array).map(|all| all.iter().filter_map(config).collect());
        Self { licence, gated: text("extra_gated_prompt"), configs: configs.unwrap_or_default() }
    }
}

/// A `configs` entry: `data_files` a glob, a list of them (the `train` split), or a list of
/// `{split, path}`.
fn config(entry: &Value) -> Option<Config> {
    let name = entry.get("config_name")?.as_str()?.to_owned();
    let default = entry.get("default").and_then(Value::as_bool).unwrap_or(false);
    let globs = |value: &Value| match value {
        Value::Array(items) => items.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        other => other.as_str().map(str::to_owned).into_iter().collect(),
    };
    let splits = match entry.get("data_files")? {
        Value::Array(items) if items.iter().all(Value::is_object) => items
            .iter()
            .filter_map(|item| Some((item.get("split")?.as_str()?.to_owned(), globs(item.get("path")?))))
            .collect(),
        other => vec![("train".to_owned(), globs(other))],
    };
    Some(Config { name, default, splits })
}

/// The config and split `options` asks for, or the defaults, and the files of `listed` they read.
pub fn pick(listed: &[String], card: Card, options: &DatasetOptions) -> Result<Picked, String> {
    let data: Vec<&String> = listed.iter().filter(|path| is_data(path)).collect();
    let configs = if card.configs.is_empty() { vec![by_name(&data)] } else { card.configs.iter().map(copy).collect() };
    let config = chosen(&configs, options.config.as_deref())?;
    let names: Vec<&str> = config.splits.iter().map(|(name, _)| name.as_str()).collect();
    let split = match options.split.as_deref() {
        Some(asked) if names.contains(&asked) => asked.to_owned(),
        Some(asked) => {
            return Err(format!(
                "the config `{}` has no split `{asked}`; its splits are {}",
                config.name,
                listed_words(&names)
            ));
        }
        None if names.contains(&"test") => "test".to_owned(),
        None if names.len() == 1 => names.concat(),
        None => return Err(format!("pick a split with `--split <name>`: {}", listed_words(&names))),
    };
    let globs = config.splits.iter().filter(|(name, _)| *name == split).flat_map(|(_, globs)| globs);
    let files = matching(&data, globs)?;
    if files.is_empty() {
        return Err(format!("the split `{split}` of the config `{}` has no data files here", config.name));
    }
    Ok(Picked { config: config.name.clone(), split, files, card })
}

fn copy(config: &Config) -> Config {
    Config { name: config.name.clone(), default: config.default, splits: config.splits.clone() }
}

/// The config named `asked`, else the default one, else the only one.
fn chosen<'c>(configs: &'c [Config], asked: Option<&str>) -> Result<&'c Config, String> {
    let names: Vec<&str> = configs.iter().map(|config| config.name.as_str()).collect();
    let asked_for = |asked: &str| configs.iter().find(|config| config.name == asked);
    let fallback =
        || configs.iter().find(|config| config.default).or_else(|| configs.first().filter(|_| configs.len() == 1));
    let found = asked.map_or_else(fallback, asked_for);
    found.ok_or_else(|| {
        asked.map_or_else(
            || format!("pick a config with `--config <name>`: {}", listed_words(&names)),
            |asked| format!("the dataset has no config `{asked}`; its configs are {}", listed_words(&names)),
        )
    })
}

/// The one config of a folder without `configs`: its data files by the split their names give,
/// each file its own glob.
fn by_name(data: &[&String]) -> Config {
    let mut splits: Vec<(String, Vec<String>)> = Vec::new();
    for path in data {
        let split = split_of(path);
        match splits.iter_mut().find(|(name, _)| *name == split) {
            Some((_, files)) => files.push(globset::escape(path)),
            None => splits.push((split, vec![globset::escape(path)])),
        }
    }
    Config { name: "default".to_owned(), default: true, splits }
}

/// The split a data file's path names, by the Hub's rule: a folder named after a split, then a
/// `<split>-00000-of-00003` file, then a split word in the file name between non-letters; else
/// `train`.
pub fn split_of(path: &str) -> String {
    let (folders, file) = path.rsplit_once('/').unwrap_or(("", path));
    if let Some(split) = folders.split('/').find_map(named) {
        return split.to_owned();
    }
    if let Some((name, rest)) = file.split_once('-') {
        let shard = rest.split('.').next().unwrap_or_default();
        let parts: Vec<&str> = shard.split('-').collect();
        if matches!(parts.as_slice(), [from, "of", total] if digits(from) && digits(total)) {
            return named(name).unwrap_or(name).to_owned();
        }
    }
    file.split(|c: char| !c.is_ascii_alphabetic()).find_map(named).unwrap_or("train").to_owned()
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The split `word` names, in any case.
fn named(word: &str) -> Option<&'static str> {
    let lower = word.to_ascii_lowercase();
    SPLITS.iter().find(|(_, words)| words.contains(&lower.as_str())).map(|(split, _)| *split)
}

fn is_data(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, suffix)| DATA.contains(&suffix.to_ascii_lowercase().as_str()))
}

/// The data files any of `globs` matches, in path order.
fn matching<'g>(data: &[&String], globs: impl Iterator<Item = &'g String>) -> Result<Vec<String>, String> {
    let mut set = GlobSetBuilder::new();
    for glob in globs {
        let built = GlobBuilder::new(glob).literal_separator(true).build();
        set.add(built.map_err(|error| format!("the card's data file `{glob}` is not a glob: {error}"))?);
    }
    let set = set.build().map_err(|error| error.to_string())?;
    let mut files: Vec<String> =
        data.iter().filter(|path| set.is_match(path.as_str())).map(|path| (*path).clone()).collect();
    files.sort();
    Ok(files)
}

fn listed_words(names: &[&str]) -> String {
    names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
}
