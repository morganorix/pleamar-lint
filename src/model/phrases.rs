//! The sentences that both the model and the view write.

/// The other cuts folded into a sequence, as they are said of it.
#[must_use]
pub fn folded_note(folded: &[Vec<String>]) -> Option<String> {
    let cuts: Vec<String> = folded.iter().map(|calls| calls.join(" + ")).collect();
    let what = if cuts.len() == 1 { "cut" } else { "cuts" };
    (!cuts.is_empty()).then(|| format!("{} other {what} of these lines folded here: {}", cuts.len(), cuts.join("; ")))
}
