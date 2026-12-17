//! Shared by the tests that run the program.

/// The output of the program as text.
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
