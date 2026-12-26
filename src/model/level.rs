//! How serious a finding is: the level of its rule.

use crate::model::syntax;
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

    /// The level of the rule `name`. Among the findings of the linter itself, a badly written file (`syntax`) does
    /// not run: [`Level::Critical`]; `exception` and `baseline` are [`Level::Medium`].
    #[must_use]
    pub fn of(&self, name: &str) -> Level {
        let own = if name == syntax::RULE { Level::Critical } else { Level::Medium };
        self.0.get(name).copied().unwrap_or(own)
    }
}
