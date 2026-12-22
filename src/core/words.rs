//! Words of a source text: identifiers, whatever their case.

/// Every identifier (letters of any alphabet, digits and `_`) of `text`.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .filter(|word| word.starts_with(|first: char| !first.is_numeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_of_any_case() {
        let found: Vec<&str> = words("fooBar(PG_X, 2x) a_eps.on-9").collect();
        assert_eq!(found, ["fooBar", "PG_X", "a_eps", "on"]);
    }
}
