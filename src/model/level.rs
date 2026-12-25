//! How serious a finding is: the level of its rule.

use serde::Deserialize;
use std::collections::BTreeMap;

/// How serious the findings of a rule are, the most serious first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// It crashes or does not work when run.
    Critical,
    /// A wrong result, or a likely trap.
    High,
    /// Code hard to maintain.
    Medium,
    /// Presentation, quick to fix.
    Low,
}

impl Level {
    /// The word of the level, as written in the configuration and in the output.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }
}

/// How the findings of a run are ranked and shown: the level of each configured rule, by name,
/// and whether `--each` asked for one line per finding (it goes from the runner to the output with them).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Levels {
    ranks: BTreeMap<&'static str, Level>,
    each: bool,
}

impl Levels {
    /// Notes the level of the rule `name`.
    pub(crate) fn set(&mut self, name: &'static str, level: Level) {
        self.ranks.insert(name, level);
    }

    /// The level of the rule `name`; [`Level::Medium`] for a name that is not a configured rule
    /// (the findings of the linter itself: `exception`, `baseline`).
    #[must_use]
    pub fn of(&self, name: &str) -> Level {
        self.ranks.get(name).copied().unwrap_or(Level::Medium)
    }

    /// Asks for one line per finding (`--each`).
    pub(crate) fn keep_each(&mut self) {
        self.each = true;
    }

    /// Whether every finding takes its own line.
    #[must_use]
    pub fn each(&self) -> bool {
        self.each
    }
}
