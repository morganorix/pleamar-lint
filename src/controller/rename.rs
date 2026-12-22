//! `--rename`: reads the map and the files, checks everything, then writes.

use crate::model::error::Error;
use crate::model::rename::{Renaming, read_map, rename};
use crate::service::configuration::ignored_by;
use crate::service::files::{is_plain_file, read_bytes, read_text, write_text_atomically};
use crate::service::git::Repository;
use std::path::Path;

/// Extensions of the files renamed, besides the files without one.
const EXTENSIONS: [&str; 9] = ["plm", "luau", "sh", "py", "rs", "toml", "md", "json", "fish"];

/// Renames in the project at `root` as the file `map` says; writes nothing when it refuses or
/// with `dry_run`. Files that are not UTF-8 are left alone.
///
/// # Errors
///
/// [`Error::Read`] when the map or a file cannot be read or written, [`Error::Command`] when git
/// refuses.
pub fn run(root: &Path, configuration: &Path, map: &Path, dry_run: bool) -> Result<Renaming, Error> {
    let ignored = ignored_by(configuration)?;
    let (names, mut refusals) = read_map(&map.display().to_string(), &read_text(map)?);
    let repository = Repository::open(root).map_err(Error::Command)?;
    let (mut files, mut others) = (Vec::new(), Vec::new());
    for path in repository.files().map_err(Error::Command)? {
        let known = Path::new(&path).extension().is_none_or(|extension| EXTENSIONS.iter().any(|one| extension == *one));
        if !ignored.contains(&path)
            && is_plain_file(root, &path)?
            && let Ok(text) = String::from_utf8(read_bytes(&root.join(&path))?)
        {
            if known {
                files.push((path, text));
            } else if !text.contains('\0') {
                others.push((path, text));
            }
        }
    }
    let mut renaming = rename(&names, &files);
    renaming.unread = names.holders(&others);
    refusals.append(&mut renaming.refusals);
    renaming.refusals = refusals;
    if renaming.refusals.is_empty() && !dry_run {
        for (path, text) in &renaming.changed {
            write_text_atomically(&root.join(path), text)?;
        }
    }
    Ok(renaming)
}
