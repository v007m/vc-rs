//! What the importers' tests read from a draft that was refused.

use vc_interfaces::{ImportDraft, ImportError};

/// Why the file could not be read, of a read refused as invalid.
pub fn reason(result: Result<ImportDraft, ImportError>) -> String {
    match result {
        Err(ImportError::Invalid { reason, .. }) => reason,
        other => panic!("expected an invalid import: {other:?}"),
    }
}
