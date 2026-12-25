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

/// The level of each configured rule, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Levels(BTreeMap<&'static str, Level>);

impl Levels {
    /// Notes the level of the rule `name`.
    pub(crate) fn set(&mut self, name: &'static str, level: Level) {
        self.0.insert(name, level);
    }

    /// The level of the rule `name`; [`Level::Medium`] for a name that is not a configured rule
    /// (the findings of the linter itself: `exception`, `baseline`).
    #[must_use]
    pub fn of(&self, name: &str) -> Level {
        self.0.get(name).copied().unwrap_or(Level::Medium)
    }
}
