//! `--format text`, the default: the lines of [`report`](crate::view::report).

use crate::view::output::{Check, CheckOutput, Printed};
use crate::view::report::{doubt_lines, error_line, scoped_lines};

/// Lines for a person or for Claude.
#[derive(Debug)]
pub struct TextOutput;

impl CheckOutput for TextOutput {
    fn printed(&self, check: &Check<'_>) -> Printed {
        // With a rule that did not run: the findings and the doubts, never a green line.
        let output = if check.errors.is_empty() || !check.report.is_clean() {
            scoped_lines(check.report, check.levels, check.summary)
        } else {
            doubt_lines(check.report, check.levels)
        };
        Printed { output, errors: check.errors.iter().map(|error| error_line(error)).collect() }
    }
}
