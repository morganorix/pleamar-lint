//! What a rule that runs an external program tells the service that runs it: no process, no file here.

use crate::core::path::parent_folder;
use crate::model::finding::LineFinding;
use crate::model::source::Source;
use std::path::Path;

/// What a run of the program gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    /// Exit code; `None` when a signal ended the program.
    pub code: Option<i32>,
    /// Standard output.
    pub stdout: String,
    /// Error output.
    pub stderr: String,
}

/// Reads a file of the project by its path relative to the root; `None` when it is not one.
pub type ReadProject<'read> = &'read mut dyn FnMut(&str) -> Option<String>;

/// A settings file of the disk, in the project or above it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsFile {
    /// No file there.
    Absent,
    /// A file that cannot be read.
    Unreadable,
    /// Its content.
    Text(String),
}

/// Reads a settings file by its absolute path.
pub type ReadSettings<'read> = &'read mut dyn FnMut(&Path) -> SettingsFile;

/// A rule whose findings come from an external program run on each file it reads.
pub trait ToolRule {
    /// Name of the program, searched in the `vendor` folder of the skill then in `PATH`.
    fn program(&self) -> &'static str;

    /// The options that change what the program says, as text: written into the key of the cache.
    fn settings(&self) -> String;

    /// The scene whose Luau definitions the program is given, if it needs them.
    fn scene(&self) -> Option<&str> {
        None
    }

    /// Whether the program is run on the file `path`, one of those the rule reads. By default on each of them.
    fn runs_on(&self, path: &str, text: &str) -> bool {
        let _ = (path, text);
        true
    }

    /// Whether what the program says is kept between two runs. `false` for a program that reads what the key of the
    /// cache cannot name: it then runs each time. By default `true`.
    fn keeps_outputs(&self) -> bool {
        true
    }

    /// Arguments that check the file `path` (relative to the project root, which is the working
    /// folder), whose content is `text`. `definitions` is the file of definitions, when `scene` is given.
    fn arguments(&self, path: &str, text: &str, definitions: Option<&str>) -> Vec<String>;

    /// Names of the configuration files the program looks for in the folder of each file it reads and in
    /// every folder above, up to `/` (found or not: a new one changes the result). Written into the key of the cache.
    fn configuration_names(&self) -> &'static [&'static str] {
        &[]
    }

    /// The files, besides the file itself, that its result depends on, transitively: `read` gives
    /// the content of a project file.
    fn dependencies(&self, path: &str, text: &str, read: ReadProject<'_>) -> Vec<String>;

    /// The findings of the file `path` in `output`.
    ///
    /// # Errors
    ///
    /// What is wrong with an output that cannot be trusted (failure, text of no known shape).
    fn interpret(&self, path: &str, output: &ToolOutput) -> Result<Vec<LineFinding>, String>;

    /// The findings of the file at `index` of `files` in `output`, that of a run in the folder `root`, each with the index of its own file: a program may
    /// find something in another file than the one it is given. `files`: all those the rule reads, sorted by path. What
    /// is said of one file by the runs on two others is told once. By default what [`ToolRule::interpret`] finds.
    ///
    /// # Errors
    ///
    /// As for [`ToolRule::interpret`].
    fn interpret_among(
        &self,
        root: &Path,
        index: usize,
        files: &[Source<'_>],
        output: &ToolOutput,
    ) -> Result<Vec<(usize, LineFinding)>, String> {
        let _ = root;
        let path = files.get(index).map_or("", |source| source.path);
        Ok(self.interpret(path, output)?.into_iter().map(|finding| (index, finding)).collect())
    }

    /// What the rule asks of its files as a whole, each with the index of its file in `files`:
    /// all the files the rule reads, sorted by path. `root` is the project root, absolute; `read`
    /// gives the settings files. Made at each run, never kept. By default nothing.
    fn doubts_of_files(&self, root: &Path, files: &[Source<'_>], read: ReadSettings<'_>) -> Vec<(usize, LineFinding)> {
        let _ = (root, files, read);
        Vec::new()
    }
}

/// The path `reference`, written in the file `from`, as a path relative to the project root;
/// `None` when it leaves the project or is absolute.
#[must_use]
pub fn resolve(from: &str, reference: &str) -> Option<String> {
    if reference.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = parent_folder(from).split('/').collect();
    parts.retain(|part| !part.is_empty());
    for part in reference.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

/// `text` on one line: spaces folded, cut to `limit` characters with `…`.
#[must_use]
pub fn short(text: &str, limit: usize) -> String {
    let folded = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if folded.chars().count() <= limit {
        return folded;
    }
    let mut cut: String = folded.chars().take(limit.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// `path` as the program writes it: without a leading `./`.
#[must_use]
pub fn plain(path: &str) -> &str {
    path.strip_prefix("./").unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_resolved_from_the_folder_of_the_file() {
        assert_eq!(resolve("bin/a", "./lib.sh").as_deref(), Some("bin/lib.sh"));
        assert_eq!(resolve("bin/a", "../lib/x.sh").as_deref(), Some("lib/x.sh"));
        assert_eq!(resolve("a", "x").as_deref(), Some("x"));
        assert_eq!(resolve("a", "../x"), None);
        assert_eq!(resolve("a", "/etc/x"), None);
    }

    #[test]
    fn short_text_is_folded_and_cut() {
        assert_eq!(short("a\n\tb   c", 10), "a b c");
        assert_eq!(short("abcdefgh", 5), "abcd…");
    }
}
