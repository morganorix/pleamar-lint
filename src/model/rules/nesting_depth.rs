//! `nesting-depth`: in Luau, no more than `max_depth` blocks open inside one another in a function
//! (`if`, `for`, `while`, `repeat`, `do`, a function defined inside), and the same outside any
//! function. The finding is on the block that crosses the limit, not on those inside it. An `if`
//! expression is no block.
//!
//! Options: `max_depth` (default 3).

use crate::core::luau::tree::{Outermost, Tree};
use crate::model::ReadFile;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::limit;
use serde::Deserialize;

/// Name of the kind of rule.
pub const NAME: &str = "nesting-depth";

pub(in crate::model) const DEFAULT_MAXIMUM_DEPTH: usize = 3;

/// Options of `nesting-depth`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestingDepthOptions {
    /// Number of blocks open inside one another at most (default 3).
    #[serde(rename = "max_depth")]
    pub maximum_depth: Option<toml::Value>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct NestingDepth {
    maximum_depth: usize,
}

impl Configurable for NestingDepth {
    type Options = NestingDepthOptions;

    fn configured(options: NestingDepthOptions) -> Result<Self, String> {
        let maximum_depth = limit(options.maximum_depth, "max_depth", DEFAULT_MAXIMUM_DEPTH)?;
        Ok(Self { maximum_depth })
    }
}

impl NestingDepth {
    fn judge(&self, tree: &Tree) -> Vec<LineFinding> {
        let crossing = tree.blocks().iter().filter(|block| block.level == self.maximum_depth + 1);
        let found = crossing.map(|block| {
            let name = match &block.outermost {
                Outermost::Named(name) => format!("`{name}`"),
                Outermost::Anonymous => "anonymous function".to_owned(),
                Outermost::TopLevel => "top-level code".to_owned(),
            };
            let message = format!(
                "{name} nests {} levels ({} at most): leave early, or move the inner blocks to a function",
                block.level, self.maximum_depth
            );
            LineFinding::new(block.line, message)
        });
        found.collect()
    }
}

impl Rule for NestingDepth {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        self.check_read(&ReadFile::new("", text))
    }
}

impl ReadingRule for NestingDepth {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        self.judge(file.script())
    }
}
