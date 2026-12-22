//! What renaming and proofs read of the configuration, which they can do without.

use crate::model::configuration::Ignored;
use crate::model::error::Error;
use crate::service::files::read_text_if_present;
use std::path::Path;

/// The `[project] ignore` of the configuration at `path`; nothing when there is no such file.
///
/// # Errors
///
/// [`Error::Read`] when the file cannot be read, [`Error::Configuration`] when it is refused.
pub fn ignored_by(path: &Path) -> Result<Ignored, Error> {
    let Some(text) = read_text_if_present(path)? else { return Ok(Ignored::default()) };
    Ignored::parse(&text).map_err(|error| Error::Configuration {
        path: path.display().to_string(),
        line: error.line,
        message: error.message,
    })
}
