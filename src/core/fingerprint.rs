//! Content fingerprints (SHA-256), the key of the cache and of the baseline in later lots.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::OnceLock;

/// The parts of a key, each written with its length: no two lists of parts make the same text.
#[must_use]
pub fn joined(parts: &[String]) -> String {
    parts.iter().fold(String::new(), |mut text, part| {
        // Writing to a `String` cannot fail.
        let _ = writeln!(text, "{}:{part}", part.len());
        text
    })
}

/// Lower-case hexadecimal SHA-256 of `content`.
#[must_use]
pub fn fingerprint(content: &[u8]) -> String {
    let digest = Sha256::digest(content);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        // Writing to a `String` cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The fingerprints of the texts one run read, each made once, when first asked for.
#[derive(Debug, Default)]
pub struct Fingerprints<'texts>(BTreeMap<&'texts str, (&'texts str, OnceLock<String>)>);

impl<'texts> Fingerprints<'texts> {
    /// Those of `texts`, by path.
    #[must_use]
    pub fn new(texts: &'texts BTreeMap<String, String>) -> Self {
        Self(texts.iter().map(|(path, text)| (path.as_str(), (text.as_str(), OnceLock::new()))).collect())
    }

    /// The fingerprint of `text`, read at `path`. Another text than the one the run read there has its own.
    #[must_use]
    pub fn of(&self, path: &str, text: &str) -> String {
        match self.0.get(path) {
            Some((known, made)) if *known == text => made.get_or_init(|| fingerprint(text.as_bytes())).clone(),
            _ => fingerprint(text.as_bytes()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_changed_since_the_run_read_it_has_its_own_fingerprint() {
        let texts = BTreeMap::from([("a".to_owned(), "one".to_owned())]);
        let known = Fingerprints::new(&texts);
        for (path, text) in [("a", "one"), ("a", "one"), ("a", "two"), ("b", "one")] {
            assert_eq!(known.of(path, text), fingerprint(text.as_bytes()), "{path} {text}");
        }
    }

    #[test]
    fn fingerprint_of_empty_content_is_the_known_digest() {
        assert_eq!(fingerprint(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn fingerprint_changes_with_content() {
        assert_ne!(fingerprint(b"a"), fingerprint(b"b"));
    }
}
