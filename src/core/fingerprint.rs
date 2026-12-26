//! Content fingerprints (SHA-256), the key of the cache and of the baseline in later lots.

use sha2::{Digest, Sha256};
use std::fmt::Write as _;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_of_empty_content_is_the_known_digest() {
        assert_eq!(fingerprint(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn fingerprint_changes_with_content() {
        assert_ne!(fingerprint(b"a"), fingerprint(b"b"));
    }
}
