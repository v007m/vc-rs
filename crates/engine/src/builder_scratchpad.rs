//! The builder's Scratch Pad constructors (D1681, D1682): the Client's root when no project is
//! open.

use std::path::Path;

use vc_adapter_system::{SystemEnvironment, UserData};

use crate::{EngineBuilder, EngineError};

impl EngineBuilder {
    /// A builder rooted at the Scratch Pad in the user data folder (D1681, D1682), made and seeded
    /// when missing; the Client's place when no project is open.
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] when no user data folder is known (`HOME`, or `APPDATA` on
    /// Windows, is unset); [`EngineError::Sources`] when it cannot be made.
    pub fn scratchpad() -> Result<Self, EngineError> {
        let data = UserData::default_path(&SystemEnvironment::capture()).ok_or_else(|| EngineError::Setting {
            origin: "Scratch Pad".to_owned(),
            reason: "no user data folder: HOME (APPDATA on Windows) is not set".to_owned(),
            help: Some("set HOME, or open a project with `--project <folder>`".to_owned()),
        })?;
        Self::scratchpad_at(&data)
    }

    /// [`EngineBuilder::scratchpad`] in the data folder `data` (tests and launchers that know it).
    ///
    /// # Errors
    ///
    /// [`EngineError::Sources`] when the Scratch Pad cannot be made.
    pub fn scratchpad_at(data: &Path) -> Result<Self, EngineError> {
        let folder = UserData::scratchpad(data).map_err(|error| EngineError::Sources {
            reason: format!("the Scratch Pad in {}: {error}", data.display()),
        })?;
        Ok(Self::new(folder).in_scratchpad())
    }
}
