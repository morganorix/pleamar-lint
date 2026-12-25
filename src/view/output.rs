//! What a check prints, whatever its form: one implementation of [`CheckOutput`] per format.

use crate::model::arrangement::Detail;
use crate::model::error::Error;
use crate::model::finding::Report;
use crate::model::format::Format;
use crate::model::level::Levels;
use crate::model::scope::Summary;
use crate::view::github::GithubOutput;
use crate::view::json::JsonOutput;
use crate::view::text::TextOutput;

/// What a check found.
#[derive(Debug, Clone, Copy)]
pub struct Check<'a> {
    /// Findings and counts.
    pub report: &'a Report,
    /// What was checked.
    pub summary: &'a Summary,
    /// Level of each rule.
    pub levels: &'a Levels,
    /// Grouped, or one line per finding.
    pub detail: Detail,
    /// Faults and files corrected by `--fix`.
    pub fixed: Option<(usize, usize)>,
    /// One per rule that could not run.
    pub errors: &'a [Error],
}

/// The lines of a check for each output of the program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Printed {
    /// For the standard output.
    pub output: Vec<String>,
    /// For the error output, written after `output`.
    pub errors: Vec<String>,
}

/// One form of the output of a check.
pub trait CheckOutput {
    /// The lines to print for `check`.
    fn printed(&self, check: &Check<'_>) -> Printed;
}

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
