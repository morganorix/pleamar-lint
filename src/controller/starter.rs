//! `--init`: the starting configuration of a project.

use crate::model::error::Error;
use crate::service::files::write_new_text;
use std::path::Path;

/// Rules a new project can start with, as `docs/start.md` explains them.
const STARTER: &str = include_str!("../model/starter.toml");

/// Writes the starting configuration to `configuration`; a file already there is left as it is.
///
/// # Errors
///
/// [`Error::Read`] when the file exists or cannot be written.
pub fn run(configuration: &Path) -> Result<(), Error> {
    write_new_text(configuration, STARTER)
}
