//! The implementation of [`CheckOutput`] for each format.

use crate::model::format::Format;
use crate::view::github::GithubOutput;
use crate::view::json::JsonOutput;
use crate::view::output::CheckOutput;
use crate::view::text::TextOutput;

/// The output of `format`; `folder` leads from the current folder to the project root (empty, or
/// ending with `/`).
#[must_use]
pub fn check_output(format: Format, folder: String) -> Box<dyn CheckOutput> {
    match format {
        Format::Text => Box::new(TextOutput),
        Format::Json => Box::new(JsonOutput),
        Format::Github => Box::new(GithubOutput { folder }),
    }
}
