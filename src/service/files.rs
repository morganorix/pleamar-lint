//! Reading the project: its files and its configuration.

use crate::core::path::relative;
use crate::model::configuration::Ignored;
use crate::model::error::Error;
use crate::service::git::Repository;
use std::collections::BTreeSet;
use std::convert::Infallible;
use std::fs::{self, FileType};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

/// Folder never entered: git internals hold no project file.
const SKIPPED_FOLDER: &str = ".git";

/// Every regular file under `root`, relative to it with `/` separators, sorted. Symbolic links
/// are not followed, and `.git` folders are skipped.
///
/// # Errors
///
/// [`Error::Read`] when a folder cannot be listed.
pub fn project_files(root: &Path) -> Result<Vec<String>, Error> {
    project_files_without(root, |_| false)
}

/// The [`project_files`] that `skipped` does not accept; a folder it accepts is not entered.
///
/// # Errors
///
/// Those of [`project_files`].
pub fn project_files_without(root: &Path, skipped: impl Fn(&str) -> bool) -> Result<Vec<String>, Error> {
    walked(root, skipped, FileType::is_file, |_, error| Err(error))
}

/// The links that [`project_files_without`] leaves out, each with what it points to.
///
/// # Errors
///
/// Those of [`project_files`].
pub fn project_links(root: &Path, skipped: impl Fn(&str) -> bool) -> Result<Vec<(String, PathBuf)>, Error> {
    let links = walked(root, skipped, FileType::is_symlink, |_, error| Err(error))?;
    links
        .into_iter()
        .map(|path| {
            let full = root.join(&path);
            fs::read_link(&full).map(|target| (path, target)).map_err(|error| read_error(&full, &error))
        })
        .collect()
}

/// The entries under `root` that are of the `wanted` kind and that `skipped` does not accept; `unread` says whether the walk goes on
/// past a folder or an entry that cannot be read.
fn walked<Stop>(
    root: &Path,
    skipped: impl Fn(&str) -> bool,
    wanted: impl Fn(&FileType) -> bool,
    mut unread: impl FnMut(&Path, Error) -> Result<(), Stop>,
) -> Result<Vec<String>, Stop> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) => {
                unread(&folder, read_error(&folder, &error))?;
                continue;
            }
        };
        for entry in entries {
            // Such an error has no path of its own: the folder is named.
            let Some(entry) = readable(entry, &folder, &mut unread)? else { continue };
            let Some(kind) = readable(entry.file_type(), &entry.path(), &mut unread)? else { continue };
            let Some(path) = relative(root, &entry.path()).filter(|path| !skipped(path)) else { continue };
            if kind.is_dir() && entry.file_name() != SKIPPED_FOLDER {
                folders.push(entry.path());
            } else if wanted(&kind) {
                found.push(path);
            }
        }
    }
    found.sort_unstable();
    Ok(found)
}

/// The value of `read`; when there is none, `path` is given to `unread`.
fn readable<Value, Stop>(
    read: std::io::Result<Value>,
    path: &Path,
    unread: &mut impl FnMut(&Path, Error) -> Result<(), Stop>,
) -> Result<Option<Value>, Stop> {
    match read {
        Ok(value) => Ok(Some(value)),
        Err(error) => unread(path, read_error(path, &error)).map(|()| None),
    }
}

/// What git ignores under `root`; without git, nothing is ignored by it.
fn ignored_by_git(root: &Path) -> BTreeSet<String> {
    Repository::open(root).and_then(|repository| repository.ignored()).unwrap_or_default()
}

/// Every file of the project, those of `[project] ignore` too, and what cannot be read. Those of
/// `read` are always among them: they are what is left when `root` cannot be read.
#[must_use]
pub fn listed_readable_files(root: &Path, read: &[String]) -> (Vec<String>, Vec<String>) {
    let by_git = ignored_by_git(root);
    let mut shut = Vec::new();
    // Nothing stops this walk: what cannot be read is only named.
    let walk: Result<_, Infallible> = walked(
        root,
        |path| by_git.contains(path),
        FileType::is_file,
        |path, _| {
            let inside = relative(root, path).filter(|inside| !inside.is_empty());
            shut.push(inside.unwrap_or_else(|| path.display().to_string()));
            Ok(())
        },
    );
    let Ok(mut files) = walk;
    files.extend(read.iter().cloned());
    files.sort_unstable();
    files.dedup();
    (files, shut)
}

/// The files of the project, without those of `[project] ignore` nor those git ignores.
///
/// # Errors
///
/// Those of [`project_files`].
pub fn listed_files(root: &Path, ignored: &Ignored) -> Result<Vec<String>, Error> {
    let by_git = ignored_by_git(root);
    project_files_without(root, |path| by_git.contains(path) || ignored.contains(path))
}

/// From the current folder to `root`, empty or ending with `/`; `root` as given when it is not
/// inside the current folder.
#[must_use]
pub fn folder_to(root: &Path) -> String {
    let inside = std::env::current_dir()
        .and_then(|current| current.canonicalize())
        .ok()
        .zip(root.canonicalize().ok())
        .and_then(|(current, full)| full.strip_prefix(current).ok().map(Path::to_path_buf));
    let folder = inside.as_deref().unwrap_or(root).to_string_lossy();
    let folder = folder.trim_end_matches('/');
    if folder.is_empty() { String::new() } else { format!("{folder}/") }
}

/// Content of a file as text; bytes that are not UTF-8 are replaced.
///
/// # Errors
///
/// [`Error::Read`] when the file cannot be read.
pub fn read_text(path: &Path) -> Result<String, Error> {
    let bytes = fs::read(path).map_err(|error| read_error(path, &error))?;
    Ok(String::from_utf8(bytes).unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()))
}

/// Content of a file as text, or `None` when the file does not exist.
///
/// # Errors
///
/// [`Error::Read`] when the file exists and cannot be read.
pub fn read_text_if_present(path: &Path) -> Result<Option<String>, Error> {
    match fs::exists(path) {
        Ok(true) => read_text(path).map(Some),
        Ok(false) => Ok(None),
        Err(error) => Err(read_error(path, &error)),
    }
}

/// Writes `text` to `path` through a temporary file next to it then a rename: a reader sees the
/// old file or the new one, never half of it. A file that was there keeps its permissions.
///
/// # Errors
///
/// [`Error::Read`] when the folder or the file cannot be written.
pub fn write_text_atomically(path: &Path, text: &str) -> Result<(), Error> {
    let temporary = path.with_extension(format!("{}.temporary", std::process::id()));
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&temporary, text))
        .and_then(|()| match fs::metadata(path) {
            Ok(state) => fs::set_permissions(&temporary, state.permissions()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        })
        .and_then(|()| fs::rename(&temporary, path));
    written.map_err(|error| {
        let _ = fs::remove_file(&temporary);
        read_error(path, &error)
    })
}

/// Writes `text` to `path`, a new file; its folder is made if only that one is missing.
///
/// # Errors
///
/// [`Error::Read`] when the file is already there (it is left as it is) or cannot be written.
pub fn write_new_text(path: &Path, text: &str) -> Result<(), Error> {
    let folder = path.parent().filter(|folder| *folder != Path::new("") && !folder.is_dir());
    folder
        .map_or(Ok(()), fs::create_dir)
        .and_then(|()| fs::File::create_new(path))
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => {
                Error::Read { path: path.display().to_string(), message: "already there, nothing written".to_owned() }
            }
            _ => read_error(path, &error),
        })
}

/// Whether `path`, relative to `root`, is a regular file reached through no symbolic link.
///
/// # Errors
///
/// [`Error::Read`] when the system does not say.
pub fn is_plain_file(root: &Path, path: &str) -> Result<bool, Error> {
    let mut reached = root.to_path_buf();
    let mut is_file = false;
    for part in Path::new(path) {
        reached.push(part);
        match state_if_present(&reached)? {
            Some(state) if !state.is_symlink() => is_file = state.is_file(),
            _ => return Ok(false),
        }
    }
    Ok(is_file)
}

/// Whether `path` is a file or a symbolic link, not a folder nor absent.
///
/// # Errors
///
/// [`Error::Read`] when the system does not say.
pub fn is_present(path: &Path) -> Result<bool, Error> {
    Ok(state_if_present(path)?.is_some_and(|state| !state.is_dir()))
}

/// The state of `path` itself, links not followed; `None` when it is absent.
fn state_if_present(path: &Path) -> Result<Option<fs::Metadata>, Error> {
    match fs::symlink_metadata(path) {
        Ok(state) => Ok(Some(state)),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(error) => Err(read_error(path, &error)),
    }
}

/// Content of a file that must be read exactly.
///
/// # Errors
///
/// [`Error::Read`] when the file cannot be read.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|error| read_error(path, &error))
}

/// The first `length` bytes of a file, fewer when it is shorter.
///
/// # Errors
///
/// [`Error::Read`] when the file cannot be read.
pub fn read_start(path: &Path, length: u64) -> Result<Vec<u8>, Error> {
    let mut start = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(length).read_to_end(&mut start))
        .map_err(|error| read_error(path, &error))?;
    Ok(start)
}

/// Whether `path` is a folder.
#[must_use]
pub fn is_folder(path: &Path) -> bool {
    path.is_dir()
}

fn read_error(path: &Path, error: &std::io::Error) -> Error {
    Error::Read { path: path.display().to_string(), message: error.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_files_are_relative_and_sorted() {
        let root = std::env::temp_dir().join(format!("pleamar-lint-files-{}", std::process::id()));
        fs::create_dir_all(root.join("b/.git")).unwrap();
        fs::write(root.join("b/x.plm"), "").unwrap();
        fs::write(root.join("b/.git/y.plm"), "").unwrap();
        fs::write(root.join("a.sh"), "").unwrap();
        let files = project_files(&root);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(files.unwrap(), ["a.sh", "b/x.plm"]);
    }

    #[test]
    fn an_entry_that_cannot_be_read_is_named_and_the_walk_goes_on() {
        let mut named = Vec::new();
        let mut unread = |path: &Path, _| {
            named.push(path.to_path_buf());
            Ok::<_, Infallible>(())
        };
        let failing = Err::<(), _>(std::io::Error::other("broken"));
        assert!(matches!(readable(failing, Path::new("a/b"), &mut unread), Ok(None)));
        assert!(matches!(readable(Ok(1), Path::new("a/c"), &mut unread), Ok(Some(1))));
        assert_eq!(named, [Path::new("a/b")]);
    }

    #[test]
    fn a_list_that_cannot_be_made_keeps_the_files_already_read() {
        let root = std::env::temp_dir().join(format!("pleamar-lint-absent-{}", std::process::id()));
        let (files, shut) = listed_readable_files(&root, &["a.plm".to_owned()]);
        assert_eq!(files, ["a.plm"]);
        assert_eq!(shut, [root.display().to_string()]);
    }
}
