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

/// The same, with the configuration as written, from the `text` of the file at `path`: the caller
/// that needs the text too reads it once.
///
/// # Errors
///
/// Those of [`ignored_by`].
pub fn written_in(path: &Path, text: &str) -> Result<(Ignored, Written), Error> {
    let ignored = Ignored::parse(text).map_err(|error| refused(path, error))?;
    let written = Written::parse(text).map_err(|error| refused(path, error))?;
    Ok((ignored, written))
}

fn refused(path: &Path, error: ParseError) -> Error {
    Error::Configuration { path: path.display().to_string(), line: error.line, message: error.message }
}
