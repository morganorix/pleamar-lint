//! Findings and the report of a run.

/// What a rule found on one line of a file, before the file is known: a sure fault
/// ([`LineFinding::new`]) or a doubt ([`LineFinding::doubt`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineFinding {
    /// Line number, from 1.
    pub line: usize,
    /// What is wrong, in a few words; for a doubt, what is known, then a question.
    pub message: String,
    is_doubt: bool,
    /// What the baseline recognises it by, in place of the text of the line.
    source: Option<String>,
}

impl LineFinding {
    /// A sure fault on `line` (from 1).
    #[must_use]
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Self { line, message: message.into(), is_doubt: false, source: None }
    }

    /// A question on `line` (from 1) about what the rule cannot know: it never fails a run.
    #[must_use]
    pub fn doubt(line: usize, message: impl Into<String>) -> Self {
        Self { line, message: message.into(), is_doubt: true, source: None }
    }

    /// The same finding, recognised by `source` and not by the text of its line, which must not be repeated.
    #[must_use]
    pub(crate) fn with_source(self, source: String) -> Self {
        Self { source: Some(source), ..self }
    }

    /// What the baseline recognises it by, when it is not the text of its line.
    pub(crate) fn take_source(&mut self) -> Option<String> {
        self.source.take()
    }

    /// Whether this is a question, not a sure fault.
    #[must_use]
    pub fn is_doubt(&self) -> bool {
        self.is_doubt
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
    /// Whether it is a question to verify, not a sure fault.
    pub doubt: bool,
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
    /// Doubts of the other rules, sorted like `findings`: they never fail the run.
    pub doubts: Vec<Finding>,
}

impl Report {
    /// Whether the run found nothing.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }
}
