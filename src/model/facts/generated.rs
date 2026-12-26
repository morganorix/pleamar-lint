//! Whether a program writes a file, as its header says.

/// How many lines at the top of a file may say that it is generated.
const HEADER_LINES: usize = 10;

/// The words with which a file says that it is generated.
const GENERATED_WORDS: [&str; 2] = ["generated", "do not edit"];

/// Whether the header of a file says that a program writes it.
pub(in crate::model) fn says_generated(text: &str) -> bool {
    text.lines().take(HEADER_LINES).map(str::trim_start).filter(|line| line.starts_with("//")).any(|line| {
        let line = line.to_lowercase();
        GENERATED_WORDS.iter().any(|word| line.contains(word))
    })
}
