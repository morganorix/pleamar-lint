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
    options: Vec<String>,
    is_allowable: bool,
    /// The two stages of a written order that the line links against it.
    stages: Option<(String, String)>,
    /// The stage that the settings of the rule should name: the finding is about them, not about its file.
    setting: Option<String>,
    /// What two runs of a program on the same file know the fault by, when its message is not the same at each.
    known_by: Option<String>,
}

impl LineFinding {
    /// A sure fault on `line` (from 1).
    #[must_use]
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
            is_doubt: false,
            source: None,
            options: Vec::new(),
            is_allowable: false,
            stages: None,
            setting: None,
            known_by: None,
        }
    }

    /// A question on `line` (from 1) about what the rule cannot know: it never fails a run.
    #[must_use]
    pub fn doubt(line: usize, message: impl Into<String>) -> Self {
        Self { is_doubt: true, ..Self::new(line, message) }
    }

    /// The same finding, recognised by `source` and not by the text of its line, which must not be repeated.
    #[must_use]
    pub(crate) fn with_source(self, source: String) -> Self {
        Self { source: Some(source), ..self }
    }

    /// The same finding, known by `text` and not by its message when a program checks the file again.
    #[must_use]
    pub(crate) fn known_by(self, text: String) -> Self {
        Self { known_by: Some(text), ..self }
    }

    /// Whether `other`, of another run on the same file, is the same fault.
    pub(crate) fn is_again(&self, other: &Self) -> bool {
        match (&self.known_by, &other.known_by) {
            (Some(one), Some(another)) => self.line == other.line && one == another,
            _ => self == other,
        }
    }

    /// What the baseline recognises it by, when it is not the text of its line.
    pub(crate) fn take_source(&mut self) -> Option<String> {
        self.source.take()
    }

    /// The same finding, with the ways out it leaves: each in a few words, none before the others unless
    /// a fact says so.
    #[must_use]
    pub fn with_options(self, options: Vec<String>) -> Self {
        Self { options, ..self }
    }

    /// The same finding, whose last way out is to keep the line: the exception to write is told with it.
    #[must_use]
    pub(crate) fn or_allowed(self) -> Self {
        Self { is_allowable: true, ..self }
    }

    /// Whether the exception to write is one of the ways out.
    pub(crate) fn is_allowable(&self) -> bool {
        self.is_allowable
    }

    /// The same finding, which breaks a written order between two `stages`: its exceptions are counted.
    #[must_use]
    pub(crate) fn between(self, stages: Option<(String, String)>) -> Self {
        Self { stages, ..self }
    }

    /// The two stages of a written order that the line links against it.
    pub(crate) fn stages(&self) -> Option<&(String, String)> {
        self.stages.as_ref()
    }

    /// A sure fault of the settings of the rule, which do not name `stage`: no exception allows it.
    #[must_use]
    pub(crate) fn of_setting(stage: String, message: String) -> Self {
        Self { setting: Some(stage), ..Self::new(0, message) }
    }

    /// The stage that the settings should name, when the finding is about them.
    pub(crate) fn setting(&self) -> Option<&str> {
        self.setting.as_deref()
    }

    /// The ways out of the finding, empty when the rule tells none.
    #[must_use]
    pub fn options(&self) -> &[String] {
        &self.options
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
    /// The ways out, as [`LineFinding::options`]: shown under the message, unknown to the baseline.
    pub options: Vec<String>,
}

impl Finding {
    /// What `rule` says of `stage` in its settings, a question or a fault, not about a file: it has no path
    /// and no line until the text of the configuration, which no rule reads, tells them.
    pub(crate) fn of_setting(rule: &'static str, stage: String, message: String, doubt: bool) -> Self {
        Self { path: String::new(), line: 0, rule, message, source: stage, doubt, options: Vec::new() }
    }

    /// Whether it is about a setting and has not its place yet.
    #[must_use]
    pub fn is_unplaced(&self) -> bool {
        self.path.is_empty()
    }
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
