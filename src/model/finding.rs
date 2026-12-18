//! Findings and the report of a run.

/// A fault found by a rule on one line of a file, before the file is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineFinding {
    /// Line number, from 1.
    pub line: usize,
    /// What is wrong, in a few words.
    pub message: String,
}

impl LineFinding {
    /// A finding on `line` (from 1).
    #[must_use]
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Self { line, message: message.into() }
    }
}

/// A fault found in the project: shown as `path:line: rule: message`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    /// File, relative to the project root, with `/` separators.
    pub path: String,
    /// Line number, from 1.
    pub line: usize,
    /// Name of the rule (`whitespace`).
    pub rule: &'static str,
    /// What is wrong.
    pub message: String,
    /// Text of the faulty line without its edge spaces: what the baseline recognises a fault by.
    pub source: String,
}

/// Result of a run that could check the project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Findings, sorted by file, then line.
    pub findings: Vec<Finding>,
    /// Number of files read.
    pub file_count: usize,
    /// Number of rules that ran.
    pub rule_count: usize,
    /// Number of findings the baseline keeps quiet.
    pub baselined: usize,
    /// Findings of the rules in report mode, sorted like `findings`: they never fail the run.
    pub reported: Vec<Finding>,
}

impl Report {
    /// Whether the run found nothing.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }
}
