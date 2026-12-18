//! Pure compiler: source files to an immutable Program.
//!
//! The engine reads the files and hands them over as [`SourceFile`](vc_model::SourceFile)
//! values with the previous [`CompileCache`]; [`compile`] returns the program (when there are
//! no errors), every diagnostic, the file table the diagnostics point into, and the cache to
//! persist for the next run (D132). The compiler does no I/O.
//!
//! Each file goes through the per-file stages, parse → shape-check → compile parts, and the
//! cache keeps the result for files that did not change. The shapes the shape-check uses also
//! generate the editors' JSON Schemas ([`schemas`]) and the docs' keys tables ([`key_tables`]).
//!
//! ```
//! use vc_compiler::{CompileCache, CompileInput, compile};
//! use vc_model::{ContentHash, SourceFile, SourcePath};
//!
//! let path = SourcePath::new("vibranium.config.yaml").unwrap();
//! let file = SourceFile { path, text: "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n".to_owned(), hash: ContentHash::new([0; 32]) };
//! let compiled = compile(CompileInput { files: vec![file], previous: CompileCache::new(), ..CompileInput::default() });
//! assert!(compiled.program.is_some() && !compiled.diagnostics.has_errors());
//! let cache = CompileCache::from_bytes(&compiled.cache.to_bytes());
//! assert_eq!(cache, compiled.cache);
//! ```

mod body_files;
mod cache;
mod compile;
mod cursor;
mod declared;
mod docs;
mod effects;
mod graphql;
mod graphql_schema;
mod grpc;
mod help;
mod link;
mod lint;
mod matchers;
mod migrate;
mod naming;
mod parts;
mod paths;
mod plugin_format;
mod plugin_scorer;
mod plugin_type;
mod schema;
mod script;
mod shape_check;
mod shapes;
mod stage;
mod suggest;
#[cfg(test)]
mod testing;
mod value;
mod version;
mod wanted;

pub use body_files::{FilePath, FileSlot, Unreadable, body_files};
pub use cache::CompileCache;
pub use compile::{CompileInput, Compiled, compile};
pub use cursor::{Cursor, Place, cursor};
pub use declared::declared_tools;
pub use docs::key_tables;
pub use effects::effects;
pub use grpc::{import_name, is_proto, proto_descriptors, proto_roots};
pub use help::{KeyHelp, key_help, keys_at, matcher_names, takes_matchers, value_words};
pub use link::{DataWanted, PATH_RULE, ProtocolRulesRegistry, close_names, masked};
pub use naming::{camel_id, file_id, is_camel_id, is_file_id, is_lower_word, is_tag, tag};
pub use paths::SourceGlobs;
pub use plugin_format::{PluginFormatInput, PluginFormats};
pub use plugin_scorer::{PluginScorerInput, PluginScorers};
pub use plugin_type::{PluginTypeInput, PluginTypes, TypeState};
pub use schema::{FileSchema, schema_line, schemas, to_json};
pub use script::hook_exports;
pub use shapes::{article, key_order};
pub use wanted::{Settled, Wanted, WantedError, WantedRead, compile_wanted};
