//! What the judgements of several steps share: their answer, what a scene could not read and how
//! many writings make something common.

/// How many times a value is written to be a common value.
pub const COMMON: usize = 3;

/// What is to be done for a sort of values. The order is that of gravity: the last one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Answer {
    /// Nothing repeated and nothing named.
    #[default]
    NotNeeded,
    /// Named, nothing repeated.
    Present,
    /// Names exist and code repeats values all the same.
    Bypassed,
    /// Values are repeated and nothing names any.
    Absent,
    /// A missing or generated file may change the answer.
    ToCheck,
}

impl Answer {
    /// Its words in the output.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::NotNeeded => "not needed",
            Self::Present => "present",
            Self::Bypassed => "bypassed",
            Self::Absent => "absent",
            Self::ToCheck => "to check",
        }
    }

    /// The answer of a scene: whether it repeats and whether something is there to use.
    pub(in crate::model) fn of_scene(is_repeated: bool, has_means: bool, unread: Unread) -> Self {
        let answer = match (is_repeated, has_means) {
            (true, true) => Self::Bypassed,
            (true, false) => Self::Absent,
            (false, true) => Self::Present,
            (false, false) => Self::NotNeeded,
        };
        let is_open = unread.has_missing && matches!(answer, Self::Absent | Self::NotNeeded);
        // An ignored file may also hold the repetition that `present` denies.
        let is_skewed = unread.has_ignored && answer != Self::Bypassed;
        if is_open || is_skewed || (unread.is_hidden && answer != Self::Bypassed) { Self::ToCheck } else { answer }
    }

    /// The answer of a project: the gravest of those that could be judged, `to check` only when
    /// none could.
    pub(in crate::model) fn of_project(answers: &[Self]) -> Self {
        if !answers.is_empty() && answers.iter().all(|answer| *answer == Self::ToCheck) {
            return Self::ToCheck;
        }
        gravest(answers.iter().copied().filter(|answer| *answer != Self::ToCheck))
    }
}

/// What a scene could not read.
#[derive(Debug, Clone, Copy)]
pub(in crate::model) struct Unread {
    /// A missing file may hold what is absent.
    pub has_missing: bool,
    /// Generated files may hold repetitions.
    pub is_hidden: bool,
    /// The configuration ignores a file that is reached.
    pub has_ignored: bool,
}

/// The most serious of the answers.
pub(in crate::model) fn gravest(answers: impl Iterator<Item = Answer>) -> Answer {
    answers.fold(Answer::default(), |worst, next| if next > worst { next } else { worst })
}
