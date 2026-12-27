//! `--trust`: what the rules of a project would run, for the user to agree to it (`docs/project-rules.md`).

use crate::model::error::Error;
use crate::service::files::{every_file, every_link};
use crate::service::project_rules::{crate_folder, forget_builds};
use crate::service::trust::{self, BUILD_FOLDER};
use std::path::{Path, PathBuf};

/// What the user is asked to agree to.
#[derive(Debug)]
pub struct Offer {
    /// Folder of the crate of rules.
    pub folder: PathBuf,
    /// Its files, from this folder; a link comes with what it points to.
    pub files: Vec<String>,
    /// What `cargo` follows elsewhere to build it.
    pub followed: Vec<PathBuf>,
    /// Whether the user agreed already.
    pub is_given: bool,
}

/// What the crate of rules next to `configuration` would run; `None` without such a crate.
///
/// # Errors
///
/// A crate that cannot be read, or a state folder that cannot be trusted.
pub fn offer(configuration: &Path) -> Result<Option<Offer>, Error> {
    let Some(folder) = crate_folder(configuration) else { return Ok(None) };
    let files = shown_files(&folder)?;
    let (followed, is_given) = (trust::followed_files(&folder), trust::is_given(&folder)?);
    Ok(Some(Offer { folder, files, followed, is_given }))
}

/// The files of the crate `folder`, its links with what they point to, and one line for the build that `cargo` leaves
/// there: its thousands of files would hide the sources.
fn shown_files(folder: &Path) -> Result<Vec<String>, Error> {
    let build = folder.join(BUILD_FOLDER);
    let has_build = trust::has_build(folder);
    let is_build = |path: &str| has_build && path == BUILD_FOLDER;
    let mut files = every_file(folder, is_build)?;
    let links = every_link(folder, is_build)?;
    files.extend(links.into_iter().map(|(path, target)| format!("{path} -> {}", target.display())));
    files.sort_unstable();
    if has_build {
        files.push(format!(
            "{BUILD_FOLDER}/ (not listed; files: {}): what `cargo` leaves there, but the rules can run it too",
            every_file(&build, |_| false)?.len()
        ));
    }
    Ok(files)
}

/// Keeps the agreement of the user to `offer`, for the project `root`. It holds for the files shown: what is already
/// built, which may have come with the project, goes first.
///
/// # Errors
///
/// A build that cannot be removed, or an agreement that cannot be written.
pub fn accept(offer: &Offer, root: &Path) -> Result<(), Error> {
    forget_builds(root)?;
    trust::give(&offer.folder)
}
