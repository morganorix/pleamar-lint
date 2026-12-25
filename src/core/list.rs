//! A long list of names, as a line shows it.

/// The first `shown` of `names`, and how many more there are.
#[must_use]
pub fn first_of(names: &[String], shown: usize) -> String {
    let first = names.iter().take(shown).map(String::as_str).collect::<Vec<_>>().join(", ");
    match names.len().checked_sub(shown) {
        Some(more) if more > 0 => format!("{first} and {more} more"),
        _ => first,
    }
}
