//! `function-length`: a Luau function that has a name, or is stored in a name, a field or a key,
//! holds no more than `max_lines` lines between its `function` and its `end`, blank lines and
//! comments included. A function given as an argument or returned is part of the one around it.
//!
//! Options: `max_lines` (default 40).

use crate::core::luau::tree::Tree;
use crate::model::ReadFile;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::limit;
use serde::Deserialize;

/// Name of the kind of rule.
pub const NAME: &str = "function-length";

pub(in crate::model) const DEFAULT_MAXIMUM_LINES: usize = 40;

/// Options of `function-length`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FunctionLengthOptions {
    /// Number of lines a function holds at most (default 40).
    #[serde(rename = "max_lines")]
    pub maximum_lines: Option<toml::Value>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct FunctionLength {
    maximum_lines: usize,
}

impl Configurable for FunctionLength {
    type Options = FunctionLengthOptions;

    fn configured(options: FunctionLengthOptions) -> Result<Self, String> {
        let maximum_lines = limit(options.maximum_lines, "max_lines", DEFAULT_MAXIMUM_LINES)?;
        Ok(Self { maximum_lines })
    }
}

impl FunctionLength {
    fn judge(&self, tree: &Tree) -> Vec<LineFinding> {
        let found = tree.blocks().iter().filter_map(|block| {
            let name = block.function_name.as_ref()?;
            let lines = block.end_line.saturating_sub(block.line + 1);
            (lines > self.maximum_lines).then(|| {
                let message = format!(
                    "`{name}` holds {lines} lines ({} at most): cut it into smaller functions",
                    self.maximum_lines
                );
                LineFinding::new(block.line, message)
            })
        });
        found.collect()
    }
}

impl Rule for FunctionLength {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        self.check_read(&ReadFile::new("", text))
    }
}

impl ReadingRule for FunctionLength {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        self.judge(file.script())
    }
}
