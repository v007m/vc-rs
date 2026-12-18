/// Errors raised while building model data.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// The string table already holds as many strings as a [`crate::Sym`] can address.
    #[error("the string table is full ({0} strings)")]
    StringTableFull(usize),
    /// A file path that is empty, absolute or climbs out of the project with `..`.
    #[error("`{0}` is not a path inside the project")]
    InvalidSourcePath(String),
    /// The file table already holds as many files as a [`crate::SourceFileId`] can address.
    #[error("the file table is full ({0} files)")]
    FileTableFull(usize),
    /// The program already holds as many actions as an [`crate::ActionId`] can address.
    #[error("the action table is full ({0} actions)")]
    ActionTableFull(usize),
    /// An api of a type the compiler has no rules for; every type has them, so a bug (D342).
    #[error("no compile rules for {} api", .0.named())]
    NoProtocolRules(crate::Protocol),
    /// A price table that is not in the vendored file's shape (D1176).
    #[error("the price table does not read: {0}")]
    BadPriceTable(String),
}
