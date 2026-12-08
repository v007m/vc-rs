use std::collections::BTreeSet;

/// The step of a check that reported a diagnostic, in the order the steps run.
///
/// `vc check --fix` uses it to tell an error a fix causes from one the fix only uncovers, because a later step
/// runs only once the earlier ones are clean enough.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Stage {
    /// The per-file stages: syntax, shape, keys and values of one file.
    Unit,
    /// The cross-file checks that run whether or not a file has an error of its own: IDs,
    /// references, assets, datasets and protocol keys.
    Link,
    /// The checks that follow vars and reuse through the project; they run only when every
    /// file's errors are old spellings (V1019) at most.
    Follow,
    /// The lifecycle and convention lints, which run only over a program that was built.
    Lint,
    /// What the engine adds after the compile: alerts, profiles, plugins and TLS files.
    Engine,
}

/// The steps that ran in one check.
pub type Stages = BTreeSet<Stage>;
