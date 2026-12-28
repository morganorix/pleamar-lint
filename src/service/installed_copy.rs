//! The project as it is once installed (`[[project.installed]]`), for the external programs: they look for a file
//! from the place of the one that names it. A temporary folder holds the project, and each installed folder also at
//! the place it takes. The scenes and the Luau files are copied, those that git ignores too, since the engine follows
//! a link back to the project; the rest is linked. A link of the project leads to the same file of the copy.

use crate::model::installed::Installed;
use crate::service::files::private_folder;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;

/// The installed folders of a run, and the copy made the first time a program needs it.
#[derive(Debug, Default)]
pub struct InstalledProject {
    installed: Installed,
    copy: OnceLock<Result<InstalledCopy, String>>,
}

impl InstalledProject {
    /// The project where some folders take another place once `installed`.
    #[must_use]
    pub fn new(installed: Installed) -> Self {
        Self { installed, copy: OnceLock::new() }
    }

    /// The copy of the project `root`, whose files are `project`; none when no folder takes another place.
    ///
    /// # Errors
    ///
    /// Why the copy cannot be made.
    pub fn copy(&self, root: &Path, project: &[String]) -> Result<Option<&InstalledCopy>, String> {
        if self.installed.folders().next().is_none() {
            return Ok(None);
        }
        let made = self.copy.get_or_init(|| {
            InstalledCopy::make(root, project, &self.installed)
                .map_err(|error| format!("cannot copy the project as it is once installed: {error}"))
        });
        made.as_ref().map(Some).map_err(Clone::clone)
    }
}

/// A copy of the project as it is once installed, removed with this value.
#[derive(Debug)]
pub struct InstalledCopy {
    /// The temporary folder that holds all of it.
    folder: PathBuf,
    /// The root of the project, without a symbolic link.
    real_root: PathBuf,
    /// Removes the folder when this program is stopped before it does so itself.
    guard: Option<Child>,
    /// The root of the project in the copy: as deep as the real one, with what is beside the folders above it.
    pub root: PathBuf,
    /// Every file of the project, at its own place and at those it takes, sorted.
    pub project: Vec<String>,
    /// The places where a file is judged, for those that take some.
    places: BTreeMap<String, Vec<String>>,
}

impl InstalledCopy {
    fn make(root: &Path, project: &[String], installed: &Installed) -> io::Result<Self> {
        let root = fs::canonicalize(root)?;
        let mut plan = Plan::new(&root, project, installed);
        plan.add("", "")?;
        // Some files only may be checked: nobody then says that `from` is not there.
        for (from, to) in installed.folders().filter(|(from, _)| root.join(from).is_dir()) {
            plan.open(to)?;
            plan.add(to, from)?;
        }
        let folder = fs::canonicalize(private_folder("installed")?)?;
        // From here on the folder is removed whatever happens.
        let mut copy = Self {
            root: inside(&folder, &root),
            folder,
            real_root: root.clone(),
            guard: None,
            project: Vec::new(),
            places: BTreeMap::new(),
        };
        copy.guard = Some(guard(&copy.folder)?);
        fs::create_dir_all(&copy.root)?;
        link_beside(&copy.folder, &root)?;
        let mut links = Vec::new();
        for (place, entry) in &plan.entries {
            let made = copy.root.join(place);
            match entry {
                Entry::Folder => fs::create_dir(made)?,
                Entry::Kept(path) => {
                    let kept = root.join(path);
                    if fs::symlink_metadata(&kept)?.is_symlink() {
                        links.push((kept, made));
                    } else if is_code(&kept) && kept.is_file() {
                        fs::copy(kept, made)?;
                    } else {
                        symlink(kept, made)?;
                    }
                }
            }
        }
        // A link of the project leads to the same file of the copy, which is there by now.
        for (kept, made) in links {
            let target = fs::canonicalize(&kept).ok().and_then(|target| {
                let path = target.strip_prefix(&root).ok()?.to_str()?;
                Some(copy.root.join(plan.place_of(path, target.is_dir())))
            });
            symlink(target.filter(|target| target.exists()).unwrap_or(kept), made)?;
        }
        let mut every: BTreeSet<String> = project.iter().cloned().collect();
        for path in project {
            let places = plan.places_of(path);
            every.extend(places.iter().cloned());
            if !places.is_empty() {
                copy.places.insert(path.clone(), places);
            }
        }
        copy.project = every.into_iter().collect();
        Ok(copy)
    }

    /// Where the file `path` of the project is judged: the places it takes, else its own.
    pub fn places<'run>(&'run self, path: &'run str) -> impl Iterator<Item = &'run str> {
        let taken = self.places.get(path);
        let own = taken.is_none().then_some(path);
        taken.into_iter().flatten().map(String::as_str).chain(own)
    }

    /// `text`, written by a program run in the copy, as if the copy were at the place of the project. It is the same at
    /// each run, unlike the name of the copy.
    #[must_use]
    pub fn at_the_root(&self, text: &str) -> String {
        text.replace(&format!("{}/", self.folder.display()), "/")
    }

    /// `text` where a file is named as in the project, from its root, whatever its place in the copy.
    #[must_use]
    pub fn told(&self, text: &str) -> String {
        // From the root, so that an absolute path is found by the place it ends with.
        let mut text = self.at_the_root(text).replace(&format!("{}/", self.real_root.display()), "");
        for (path, places) in &self.places {
            for place in places {
                text = renamed(&text, place, path);
            }
        }
        text
    }

    /// Where a program looks for settings files above the copy itself.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// A program that waits for the end of this one, however it ends, then removes `folder`. It is out of the group that a
/// Ctrl-C stops.
fn guard(folder: &Path) -> io::Result<Child> {
    Command::new("sh")
        .args(["-c", "read -r _; rm -rf -- \"$1\"", "sh"])
        .arg(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
}

/// `text` where the path `from` is written `to`; a longer path that holds it stays. A name that may be a word (`read`)
/// is a path only after `./` or before the number of a line.
fn renamed(text: &str, from: &str, to: &str) -> String {
    let is_of_path = |one: char| one.is_alphanumeric() || matches!(one, '_' | '-' | '/');
    let may_be_word = !from.contains(['/', '.']);
    let mut whole = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(from) {
        let start = before.strip_suffix("./").unwrap_or(before);
        // A point may end a sentence.
        let end = after.trim_start_matches('.');
        let is_whole = !start.ends_with(|one| is_of_path(one) || one == '.') && !end.starts_with(is_of_path);
        let is_line =
            || after.strip_prefix(':').is_some_and(|number| number.starts_with(|one: char| one.is_ascii_digit()));
        let is_path = is_whole && (!may_be_word || before.ends_with("./") || is_line());
        whole.extend([before, if is_path { to } else { from }]);
        rest = after;
    }
    whole + rest
}

/// Links in `folder` what is beside each folder above `root`: settings files, and what the project takes from there.
fn link_beside(folder: &Path, root: &Path) -> io::Result<()> {
    for (inner, above) in root.ancestors().zip(root.ancestors().skip(1)) {
        // A folder that cannot be listed gives nothing by its names either way.
        for entry in fs::read_dir(above).into_iter().flatten().flatten().filter(|entry| entry.path() != inner) {
            symlink(entry.path(), inside(folder, &entry.path()))?;
        }
    }
    Ok(())
}

impl Drop for InstalledCopy {
    fn drop(&mut self) {
        // A folder left in the temporary folder is harmless: nothing to report. The links are removed, not followed.
        let _ = fs::remove_dir_all(&self.folder);
        if let Some(mut guard) = self.guard.take() {
            // It waits for the end of its input, which `wait` closes.
            let _ = guard.wait();
        }
    }
}

/// The absolute `path`, in `folder` instead of `/`.
fn inside(folder: &Path, path: &Path) -> PathBuf {
    folder.join(path.strip_prefix("/").unwrap_or(path))
}

/// Whether the engine looks for other files from the real place of the file `path`.
fn is_code(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "plm" || extension == "luau")
}

/// What is at one place of the copy.
#[derive(Debug, PartialEq, Eq)]
enum Entry {
    /// A folder of the copy itself: only these are written in, never what a link leads to.
    Folder,
    /// This file or folder of the project, copied or linked.
    Kept(String),
}

/// What the copy will hold, before anything is written.
struct Plan<'run> {
    root: &'run Path,
    /// The folders that hold files of the project: the others are linked whole, unless they hold code.
    listed: BTreeSet<&'run str>,
    installed: &'run Installed,
    /// By place; a folder comes before what it holds.
    entries: BTreeMap<String, Entry>,
    /// Whether each folder that is not listed holds code (built by a program, or brought by git).
    coded: BTreeMap<String, bool>,
}

impl<'run> Plan<'run> {
    fn new(root: &'run Path, project: &'run [String], installed: &'run Installed) -> Self {
        let folders = project.iter().flat_map(|path| path.match_indices('/').filter_map(|(end, _)| path.get(..end)));
        Self { root, listed: folders.collect(), installed, entries: BTreeMap::new(), coded: BTreeMap::new() }
    }

    /// Adds what the folder `from` of the project holds to the folder `to` of the copy. What is already at a place
    /// stays there.
    fn add(&mut self, to: &str, from: &str) -> io::Result<()> {
        for entry in fs::read_dir(self.root.join(from))? {
            let entry = entry?;
            // No program is given a name that is no text.
            let Ok(name) = entry.file_name().into_string() else { continue };
            if name == ".git" {
                continue;
            }
            let (place, path) = (joined(to, &name), joined(from, &name));
            let is_installed = self.installed.folders().any(|(from, _)| Path::new(&path).starts_with(from));
            if entry.file_type()?.is_dir()
                && (is_installed
                    || self.listed.contains(path.as_str())
                    || self.entries.contains_key(&place)
                    || self.holds_code(&path))
            {
                if self.open(&place).is_ok() {
                    self.add(&place, &path)?;
                }
            } else {
                self.entries.entry(place).or_insert(Entry::Kept(path));
            }
        }
        Ok(())
    }

    /// Whether the folder `path` holds a scene or a Luau file, at any depth. A link to a folder is not followed.
    fn holds_code(&mut self, path: &str) -> bool {
        if let Some(&known) = self.coded.get(path) {
            return known;
        }
        let mut is_coded = false;
        for entry in fs::read_dir(self.root.join(path)).into_iter().flatten().flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            // Every folder is looked at: the answer for each serves when this one is opened.
            is_coded |= if is_folder {
                name != ".git" && self.holds_code(&joined(path, &name))
            } else {
                is_code(Path::new(&name))
            };
        }
        self.coded.insert(path.to_owned(), is_coded);
        is_coded
    }

    /// The places that the file `path` takes, without those where another file already is.
    fn places_of(&self, path: &str) -> Vec<String> {
        let is_its_own = |place: &String| matches!(self.entries.get(place), Some(Entry::Kept(kept)) if kept == path);
        let mut places: Vec<String> = Vec::new();
        for place in self.installed.places(path).filter(is_its_own) {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        places
    }

    /// Where a link to `path` leads: the first place that this file or folder takes, else its own.
    fn place_of(&self, path: &str, is_folder: bool) -> String {
        let place = if is_folder {
            self.installed.places(&format!("{path}/")).next().map(|place| place.trim_end_matches('/').to_owned())
        } else {
            self.places_of(path).into_iter().next()
        };
        place.unwrap_or_else(|| path.to_owned())
    }

    /// Makes `place` and the folders above it folders of the copy, with what they held.
    fn open(&mut self, place: &str) -> io::Result<()> {
        let ends = place.match_indices('/').map(|(end, _)| end).chain([place.len()]);
        for folder in ends.filter_map(|end| place.get(..end)).filter(|folder| !folder.is_empty()) {
            match self.entries.get(folder) {
                Some(Entry::Folder) => {}
                None => drop(self.entries.insert(folder.to_owned(), Entry::Folder)),
                Some(Entry::Kept(path)) if self.root.join(path).is_dir() => {
                    let path = path.clone();
                    self.entries.insert(folder.to_owned(), Entry::Folder);
                    self.add(folder, &path)?;
                }
                Some(Entry::Kept(path)) => return Err(io::Error::other(format!("`{path}` is a file, not a folder"))),
            }
        }
        Ok(())
    }
}

/// `name` in `folder`, which is empty for the root.
fn joined(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_owned() } else { format!("{folder}/{name}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project of `files`, each holding its own path.
    fn project(name: &str, files: &[&str]) -> PathBuf {
        let root = private_folder(name).unwrap();
        for file in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file).unwrap();
        }
        root
    }

    fn copied(root: &Path, listed: &[&str], folders: &[(&str, &str)]) -> InstalledCopy {
        let mut installed = Installed::default();
        for (from, to) in folders {
            installed.add(from, to).unwrap();
        }
        let listed: Vec<String> = listed.iter().map(|&path| path.to_owned()).collect();
        InstalledCopy::make(root, &listed, &installed).unwrap()
    }

    fn places<'run>(copy: &'run InstalledCopy, path: &'run str) -> Vec<&'run str> {
        copy.places(path).collect()
    }

    /// A folder that git ignores is not in the list of the project, and its scenes look from the copy all the same.
    #[test]
    fn code_that_is_not_listed_is_copied_and_the_rest_linked() {
        let root = project("copy-ignored", &["w/a.plm", "made/deep/g.plm", "made/deep/i.png", "made/big/c", "node/d"]);
        let copy = copied(&root, &["w/a.plm"], &[("w", "shell")]);
        let is_link = |path: &str| fs::symlink_metadata(copy.root.join(path)).unwrap().is_symlink();
        assert!(!is_link("made/deep") && !is_link("made/deep/g.plm"));
        assert!(is_link("made/deep/i.png") && is_link("made/big") && is_link("node"));
        drop(copy);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_link_leads_to_the_place_of_its_file_in_the_copy() {
        let root = project("copy-follow", &["w/a.plm", "w/in/b.plm", "c.plm"]);
        for (link, to) in
            [("l.plm", "w/a.plm"), ("in", "w/in"), ("all", "w"), ("w/up.plm", "../c.plm"), ("out", "/usr")]
        {
            symlink(to, root.join(link)).unwrap();
        }
        symlink("nowhere", root.join("lost.plm")).unwrap();
        let copy = copied(&root, &["w/a.plm", "w/in/b.plm", "w/up.plm", "c.plm", "l.plm"], &[("w", "shell")]);
        let real = |path: &str| fs::canonicalize(copy.root.join(path)).unwrap();
        for (link, to) in [("l.plm", "shell/a.plm"), ("in", "shell/in"), ("all", "shell"), ("shell/up.plm", "c.plm")] {
            assert_eq!(real(link), copy.root.join(to), "{link}");
        }
        assert_eq!(real("out"), fs::canonicalize("/usr").unwrap());
        assert!(fs::symlink_metadata(copy.root.join("lost.plm")).unwrap().is_symlink());
        drop(copy);
        fs::remove_dir_all(root).unwrap();
    }

    /// What a stop of this program does: the input of the guard closes, and nothing else is done.
    #[test]
    fn the_guard_removes_the_copy_of_a_stopped_run() {
        let folder = private_folder("copy-guard").unwrap();
        fs::write(folder.join("a"), "a").unwrap();
        let mut waiting = guard(&folder).unwrap();
        assert!(waiting.try_wait().unwrap().is_none() && folder.exists());
        waiting.wait().unwrap();
        assert!(!folder.exists());
    }

    #[test]
    fn an_installed_file_is_at_both_places_and_one_already_there_stays() {
        let files = ["shell/a.plm", "shell/lib/k.plm", "w/a.plm", "w/b.plm", "w/lib/m.plm", "w/i.png"];
        let root = project("copy-places", &files);
        let copy = copied(&root, &files, &[("w", "shell")]);
        let read = |path: &str| fs::read_to_string(copy.root.join(path)).unwrap();
        for (place, kept) in [
            ("shell/a.plm", "shell/a.plm"),
            ("w/a.plm", "w/a.plm"),
            ("shell/b.plm", "w/b.plm"),
            ("shell/lib/k.plm", "shell/lib/k.plm"),
            ("shell/lib/m.plm", "w/lib/m.plm"),
            ("shell/i.png", "w/i.png"),
        ] {
            assert_eq!(read(place), kept, "{place}");
        }
        assert_eq!((places(&copy, "w/a.plm"), places(&copy, "w/b.plm")), (vec!["w/a.plm"], vec!["shell/b.plm"]));
        assert!(!fs::symlink_metadata(copy.root.join("shell/b.plm")).unwrap().is_symlink());
        let folder = copy.folder.clone();
        drop(copy);
        assert!(!folder.exists());
        fs::remove_dir_all(root).unwrap();
    }

    /// Folders that git ignores are linked whole: an installed file that goes into one must not be written there.
    #[test]
    fn nothing_is_written_in_the_project() {
        let root = project("copy-links", &["w/built/deep/a.plm", "built/deep/b.plm", "built/c", "other/d"]);
        let copy = copied(&root, &["w/built/deep/a.plm"], &[("w", ".")]);
        assert!(copy.root.join("built/deep/a.plm").is_file() && copy.root.join("built/deep/b.plm").is_file());
        assert!(copy.root.join("built/c").is_file());
        assert!(fs::symlink_metadata(copy.root.join("other")).unwrap().is_symlink());
        assert!(!root.join("built/deep/a.plm").exists());
        drop(copy);
        assert!(root.join("built/c").is_file() && root.join("other/d").is_file());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn what_a_program_says_names_the_project() {
        let files = ["w/lib/x.plm", "a.plm"];
        let root = project("copy-told", &files);
        let copy = copied(&root, &files, &[("w", "one"), ("w", "two")]);
        assert_eq!(places(&copy, "w/lib/x.plm"), ["one/lib/x.plm", "two/lib/x.plm"]);
        let said = format!(
            "one/lib/x.plm:2: no\n./two/lib/x.plm. new/one/lib/x.plm {0}/a.plm {0}/two/lib/x.plm:4",
            copy.root.display()
        );
        let told = "w/lib/x.plm:2: no\n./w/lib/x.plm. new/one/lib/x.plm a.plm w/lib/x.plm:4";
        assert_eq!(copy.told(&said), told);
        drop(copy);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_word_that_is_also_the_name_of_a_script_stays() {
        let root = project("copy-word", &["w/read"]);
        let copy = copied(&root, &["w/read"], &[("w", ".")]);
        assert_eq!(places(&copy, "w/read"), ["read"]);
        let said = "./read:3:1: warning: read without -r: `read`\nread:4: In read, read: no";
        let told = "./w/read:3:1: warning: read without -r: `read`\nw/read:4: In read, read: no";
        assert_eq!(copy.told(said), told);
        drop(copy);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_folder_installed_in_itself_is_copied_once() {
        let root = project("copy-inside", &["w/a.plm"]);
        let copy = copied(&root, &["w/a.plm"], &[("w", "w/in/deep")]);
        assert_eq!(copy.project, ["w/a.plm", "w/in/deep/a.plm"]);
        assert!(copy.root.join("w/in/deep/a.plm").is_file());
        drop(copy);
        fs::remove_dir_all(root).unwrap();
    }
}
