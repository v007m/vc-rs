//! The JSON Schemas `body.schema` checks name (D201), by the key each check holds: those written
//! inline, and the documents of the schema files the compile was given. A file not given is
//! left out, and its check fails at run time. The `.proto` descriptors are added the same way.

use super::Build;
use crate::link::body_schema;
use crate::schema;

impl Build<'_, '_> {
    /// Adds every schema a `body.schema` names that the program can hold.
    pub fn schemas(&mut self) {
        let (project, data) = (self.project, self.data);
        for source in &project.sources {
            for node in body_schema::nodes(source.root) {
                if body_schema::is_inline(node) {
                    self.builder.schema(body_schema::inline(source, node), schema::to_json(node));
                    continue;
                }
                let Some(path) = body_schema::path(source, node) else { continue };
                if let Some(document) = data.file(&path) {
                    self.builder.schema(path, schema::to_json(document));
                }
            }
        }
    }

    /// Adds the descriptors of every `.proto` an api file names that builds (D782).
    pub fn descriptors(&mut self) {
        for (path, encoded) in self.data.protos().encoded() {
            self.builder.descriptor(path, encoded);
        }
    }
}
