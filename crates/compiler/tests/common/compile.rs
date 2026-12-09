//! The compile loop the golden cases and the certain-fix sweep share: definition files first, then
//! again with the data and hook files that compile wanted, as the engine does.

use vc_compiler::{CompileCache, CompileInput, Compiled};
use vc_model::{Date, FileKind, SourceFile, SourcePath};

/// The day every case is compiled on, so expired skips (V3104) do not depend on the calendar.
const TODAY: &str = "2026-11-03";

/// The file at a case's project root that declares its secret names (D165).
const SECRET_SCHEMA: &str = ".env.schema";

/// Compiles the definition files in `read`, then again with the data and hook files that compile
/// wanted, until it wants no more.
pub fn compile(read: Vec<SourceFile>) -> Compiled {
    let (files, mut others): (Vec<_>, Vec<_>) =
        read.into_iter().partition(|file| FileKind::from_path(&file.path).is_some());
    let assets = Some(others.iter().map(|file| file.path.clone()).collect());
    let secret_schema = others.iter().find(|file| file.path.as_str() == SECRET_SCHEMA).cloned();
    let today = Date::parse(TODAY);
    let mut input =
        CompileInput { files, previous: CompileCache::new(), today, assets, secret_schema, ..CompileInput::default() };
    loop {
        let compiled = vc_compiler::compile(input.clone());
        let data = compiled.data_wanted.iter().map(|data| &data.path);
        let wanted: Vec<SourcePath> = data.chain(&compiled.hooks_wanted).cloned().collect();
        let (read, rest): (Vec<_>, Vec<_>) = others.into_iter().partition(|file| wanted.contains(&file.path));
        if read.is_empty() {
            return compiled;
        }
        others = rest;
        input.files.extend(read);
        input.previous = compiled.cache;
    }
}
