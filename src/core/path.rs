//! Paths shown to the user: relative to the project root, with `/` separators.

use std::path::{Component, Path};

/// `path` relative to `root`, with `/` separators; `None` when `path` is not inside `root`.
#[must_use]
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for component in rest.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

/// The folder of the relative path `path`, without a last `/`; empty at the root.
#[must_use]
pub fn parent_folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The folder of the relative path `path`, with its last `/`; empty at the root.
#[must_use]
pub fn folder_of(path: &str) -> &str {
    path.rfind('/').and_then(|end| path.get(..=end)).unwrap_or_default()
}

/// What the file `from` writes to join the file `to`, both from the root of the project.
#[must_use]
pub fn path_from(from: &str, to: &str) -> String {
    let mut here: Vec<&str> = folder_of(from).split_terminator('/').collect();
    let mut there: Vec<&str> = to.split('/').collect();
    while !here.is_empty() && there.len() > 1 && here.first() == there.first() {
        here.remove(0);
        there.remove(0);
    }
    let up = "../".repeat(here.len());
    format!("{up}{}", there.join("/"))
}

/// Extension of a `/`-separated relative path (`src/a.plm` → `plm`), if any.
#[must_use]
pub fn extension(relative_path: &str) -> Option<&str> {
    let name = relative_path.rsplit('/').next()?;
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty()).then_some(extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_path_uses_slashes() {
        assert_eq!(relative(Path::new("/project"), Path::new("/project/src/a.plm")).as_deref(), Some("src/a.plm"));
        assert_eq!(relative(Path::new("/project"), Path::new("/other/a.plm")), None);
    }

    #[test]
    fn folder_of_a_relative_path() {
        assert_eq!(parent_folder("src/View/a.plm"), "src/View");
        assert_eq!(parent_folder("a.plm"), "");
        assert_eq!(folder_of("src/View/a.plm"), "src/View/");
        assert_eq!(folder_of("a.plm"), "");
    }

    #[test]
    fn path_written_from_another_file() {
        assert_eq!(path_from("src/View/a.plm", "src/View/b.plm"), "b.plm");
        assert_eq!(path_from("src/View/a.plm", "src/Theme/b.plm"), "../Theme/b.plm");
        assert_eq!(path_from("a.plm", "src/b.plm"), "src/b.plm");
    }

    #[test]
    fn extension_of_a_relative_path() {
        assert_eq!(extension("src/View/a.plm"), Some("plm"));
        assert_eq!(extension("bin/run"), None);
        assert_eq!(extension("dir.d/.hidden"), None);
    }
}
