//! What a check and `--structure` print, whatever the form: one implementation of [`CheckOutput`] per format, chosen
//! in `choice.rs`.

use crate::model::arrangement::Detail;
use crate::model::error::Error;
use crate::model::finding::Report;
use crate::model::instruction::Advice;
use crate::model::level::Levels;
use crate::model::review::Review;
use crate::model::scope::Summary;
use crate::model::structure::Construction;
use crate::view::structure::structure_lines;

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

/// The lines of an answer for each output of the program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Printed {
    /// For the standard output.
    pub output: Vec<String>,
    /// For the error output, written after `output`.
    pub errors: Vec<String>,
}

impl Printed {
    /// `lines` for the standard output, nothing for the error output.
    #[must_use]
    pub fn lines(lines: Vec<String>) -> Self {
        Self { output: lines, errors: Vec::new() }
    }
}

/// One form of the output of the program.
pub trait CheckOutput {
    /// The lines to print for `check`.
    fn printed(&self, check: &Check<'_>) -> Printed;

    /// The lines to print for `--structure`: those of the text, unless the form has its own.
    fn structure(&self, map: &Construction, advice: &Advice, review: &Review) -> Printed {
        Printed::lines(structure_lines(map, advice, review))
    }
}
