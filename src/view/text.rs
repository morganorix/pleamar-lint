//! `--format text`, the default: the lines of [`report`](crate::view::report).

use crate::view::output::{Check, Output, Printed};
use crate::view::report::{check_lines, error_line};

/// Lines for a person or for Claude.
#[derive(Debug)]
pub struct TextOutput;

impl Output for TextOutput {
    fn printed(&self, check: &Check<'_>) -> Printed {
        let output = check_lines(check.report, check.levels, check.summary, check.errors.is_empty(), check.detail);
        Printed { output, errors: check.errors.iter().map(|error| error_line(error)).collect() }
    }
}
