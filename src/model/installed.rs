//! Where folders of the project live once installed (`[[project.installed]]`): a path written for that place
//! means nothing from the place where the file is kept.

use crate::core::path::path_from;

/// The folders that take another place once installed; none for most projects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed(Vec<Move>);

/// One folder and the place it takes, both from the root of the project, without a last `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Move {
    from: String,
    /// Empty for the root.
    to: String,
}

/// `path` with its first folder `from` changed into `to`; none when it is not in `from`.
fn moved(path: &str, from: &str, to: &str) -> Option<String> {
    let rest = if from.is_empty() { path } else { path.strip_prefix(from)?.strip_prefix('/')? };
    Some(if to.is_empty() { rest.to_owned() } else { format!("{to}/{rest}") })
}

/// The folder `written`, without its last `/`; empty for `.`.
fn folder(written: &str) -> Result<String, String> {
    let folder = written.strip_suffix('/').unwrap_or(written);
    if folder == "." {
        return Ok(String::new());
    }
    let is_plain = |part: &str| !matches!(part, "" | "." | "..") && !part.contains(['*', '\\']);
    if folder.split('/').all(is_plain) {
        Ok(folder.to_owned())
    } else {
        Err(format!("`{written}`: write a folder from the root of the project, without `*` nor `..`"))
    }
}

impl Installed {
    /// Adds the folder `from`, which takes the place `to`.
    ///
    /// # Errors
    ///
    /// What is wrong with one of the two folders.
    pub fn add(&mut self, from: &str, to: &str) -> Result<(), String> {
        let (from, to) = (folder(from)?, folder(to)?);
        if from.is_empty() {
            return Err("`from` is a folder of the project, not its root".to_owned());
        }
        if from == to {
            return Err(format!("`{from}` is installed where it is: remove the table"));
        }
        self.0.push(Move { from, to });
        Ok(())
    }

    /// The first folder that holds none of the files `paths`.
    #[must_use]
    pub fn unmatched(&self, paths: &[String]) -> Option<&str> {
        let is_empty = |one: &&Move| !paths.iter().any(|path| moved(path, &one.from, "").is_some());
        self.0.iter().find(is_empty).map(|one| one.from.as_str())
    }

    /// All that is written here, for a key of the cache.
    #[must_use]
    pub fn settings(&self) -> Vec<String> {
        self.0.iter().flat_map(|one| [one.from.clone(), one.to.clone()]).collect()
    }

    /// Each folder and the place it takes, from the root of the project; that place is empty for the root.
    pub fn folders(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|one| (one.from.as_str(), one.to.as_str()))
    }

    /// The places that the file `path` takes once installed.
    pub fn places<'run>(&'run self, path: &'run str) -> impl Iterator<Item = String> + 'run {
        self.0.iter().filter_map(move |one| moved(path, &one.from, &one.to))
    }

    /// The other paths under which the file meant by `path` may be kept: the places it takes, then the files
    /// that take its place or one of those.
    pub(in crate::model) fn others(&self, path: &str) -> Vec<String> {
        let mut found: Vec<String> = self.places(path).collect();
        let targets: Vec<String> = std::iter::once(path.to_owned()).chain(found.iter().cloned()).collect();
        for target in &targets {
            let kept = self.0.iter().filter_map(|one| moved(target, &one.to, &one.from));
            found.extend(kept.filter(|one| one != path));
        }
        found
    }

    /// What the file `from` writes to join the file `to`, each at the place it takes once installed.
    pub(in crate::model) fn path_from(&self, from: &str, to: &str) -> String {
        let place = |path: &str| self.places(path).next().unwrap_or_else(|| path.to_owned());
        path_from(&place(from), &place(to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(folders: &[(&str, &str)]) -> Installed {
        let mut installed = Installed::default();
        for (from, to) in folders {
            installed.add(from, to).unwrap();
        }
        installed
    }

    #[test]
    fn a_file_is_known_by_its_place_and_the_place_by_its_file() {
        let one = installed(&[("widgets/", "shell")]);
        assert_eq!(one.others("widgets/a.plm"), ["shell/a.plm"]);
        assert_eq!(one.others("shell/a.plm"), ["widgets/a.plm"]);
        assert_eq!(one.others("widgetsmore/a.plm"), [""; 0]);
        assert_eq!(installed(&[("widgets", ".")]).others("widgets/a.plm"), ["a.plm", "widgets/widgets/a.plm"]);
    }

    #[test]
    fn two_folders_installed_together_see_each_other() {
        let two = installed(&[("one", "shell"), ("two", "shell")]);
        assert!(two.others("one/a.plm").contains(&"two/a.plm".to_owned()));
    }

    #[test]
    fn an_import_is_written_from_the_installed_place() {
        let one = installed(&[("widgets", "shell")]);
        assert_eq!(one.path_from("widgets/a.plm", "shell/lib/kit.plm"), "lib/kit.plm");
        assert_eq!(one.path_from("widgets/a.plm", "widgets/b.plm"), "b.plm");
        assert_eq!(one.path_from("shell/a.plm", "widgets/b.plm"), "b.plm");
    }

    #[test]
    fn a_folder_that_could_match_nothing_is_refused() {
        for (from, to) in [("", "a"), (".", "a"), ("/a", "b"), ("a", "../b"), ("a/*", "b"), ("a", "a/"), ("a", "")] {
            assert!(Installed::default().add(from, to).is_err(), "{from} {to}");
        }
    }
}
