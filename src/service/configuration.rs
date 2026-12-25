//! What renaming, proofs and `--structure` read of the configuration, which they can do without.

use crate::model::configuration::{Ignored, ParseError, Written};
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
    Ignored::parse(&text).map_err(|error| refused(path, error))
}

/// The same, with the configuration as written; `None` when there is no such file.
///
/// # Errors
///
/// Those of [`ignored_by`].
pub fn written_at(path: &Path) -> Result<Option<(Ignored, Written)>, Error> {
    let Some(text) = read_text_if_present(path)? else { return Ok(None) };
    let ignored = Ignored::parse(&text).map_err(|error| refused(path, error))?;
    let written = Written::parse(&text).map_err(|error| refused(path, error))?;
    Ok(Some((ignored, written)))
}

fn refused(path: &Path, error: ParseError) -> Error {
    Error::Configuration { path: path.display().to_string(), line: error.line, message: error.message }
}
