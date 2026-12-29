//! What an import shows of its source: a URL's user and password are never in a title, a
//! refusal or a line the apps print, whatever the importer (#129).

use vc_interfaces::without_credentials;

use crate::{Changes, EngineError, ImportRequest};

impl ImportRequest {
    /// The source as it may be shown: a URL's user and password replaced by `***`.
    #[must_use]
    pub fn shown_source(&self) -> String {
        without_credentials(&self.source)
    }
}

/// `made` with every URL's user and password replaced by `***` in its titles, or in the reason
/// and help of its refusal.
pub fn shown(made: Result<Changes, EngineError>) -> Result<Changes, EngineError> {
    match made {
        Ok(mut changes) => {
            changes.titles.iter_mut().for_each(|title| *title = without_credentials(title));
            Ok(changes)
        }
        Err(EngineError::Edit { reason, help }) => Err(EngineError::Edit {
            reason: without_credentials(&reason),
            help: help.map(|help| without_credentials(&help)),
        }),
        Err(other) => Err(other),
    }
}
