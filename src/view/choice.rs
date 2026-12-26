//! The implementation of [`Output`] for each format.

use crate::model::format::Format;
use crate::view::github::GithubOutput;
use crate::view::json::JsonOutput;
use crate::view::output::Output;
use crate::view::text::TextOutput;

/// The output of `format`; `folder` leads from the current folder to the project root (empty, or
/// ending with `/`).
#[must_use]
pub fn output_of(format: Format, folder: String) -> Box<dyn Output> {
    match format {
        Format::Text => Box::new(TextOutput),
        Format::Json => Box::new(JsonOutput),
        Format::Github => Box::new(GithubOutput { folder }),
    }
}
