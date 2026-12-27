//! What git knows of the project, by running `git`. Every failure is a reason to check
//! everything, so it is returned as a short text.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

/// Changed line numbers of one file: in the base, then now.
pub type ChangedLines = (BTreeSet<usize>, BTreeSet<usize>);

/// A key of the configuration of git, and its value.
type Setting = (OsString, &'static str);

/// The repository holding the project folder.
#[derive(Debug, Clone)]
pub struct Repository {
    root: PathBuf,
    /// Folder of git's own data for this worktree.
    pub data_folder: PathBuf,
}

impl Repository {
    /// The repository of `root`.
    ///
    /// # Errors
    ///
    /// Git missing, or `root` in no repository.
    pub fn open(root: &Path) -> Result<Self, String> {
        let found = run(root, &["rev-parse", "--absolute-git-dir"])?;
        let data_folder = PathBuf::from(found.trim_end_matches('\n'));
        Ok(Self { root: root.to_path_buf(), data_folder })
    }

    /// Whether the current branch is the reference `base`.
    ///
    /// # Errors
    ///
    /// An unknown reference.
    pub fn is_on(&self, base: &str) -> Result<bool, String> {
        let commit = format!("{base}^{{commit}}");
        self.run(&["rev-parse", "--verify", "--quiet", "--end-of-options", &commit])
            .map_err(|_| format!("git failed: unknown reference `{base}`"))?;
        let full = self.run(&["rev-parse", "--symbolic-full-name", "--end-of-options", base])?;
        // A detached head is on no branch: git then fails, which is not a fault.
        let head = self.run(&["symbolic-ref", "--quiet", "HEAD"]).unwrap_or_default();
        Ok(!head.is_empty() && head.lines().next() == full.lines().last())
    }

    /// Files under the project that differ from `base`, deleted and untracked ones included.
    ///
    /// # Errors
    ///
    /// Git refusing the comparison.
    pub fn changed(&self, base: &str) -> Result<BTreeSet<String>, String> {
        let mut found = listed(&self.compared(&["--name-only", "--no-renames", "--relative", "-z", base, "--"])?);
        found.extend(listed(&self.run(&["ls-files", "--others", "--exclude-standard", "-z"])?));
        Ok(found)
    }

    /// Tracked and untracked files under the project, ignored ones left out.
    ///
    /// # Errors
    ///
    /// Git refusing the listing.
    pub fn files(&self) -> Result<BTreeSet<String>, String> {
        Ok(listed(&self.run(&["ls-files", "--cached", "--others", "--exclude-standard", "-z"])?))
    }

    /// Untracked files and folders under the project that git ignores; an ignored folder is
    /// given once, without its content. A project wholly ignored gives nothing.
    ///
    /// # Errors
    ///
    /// Git refusing the listing.
    pub fn ignored(&self) -> Result<BTreeSet<String>, String> {
        let found = self.run(&["ls-files", "--others", "--ignored", "--exclude-standard", "--directory", "-z"])?;
        let entries = listed(&found).into_iter().map(|path| path.trim_end_matches('/').to_owned());
        Ok(entries.filter(|path| path != ".").collect())
    }

    /// Content of `path` in `base`; `None` when it was not there.
    ///
    /// # Errors
    ///
    /// Git failing to list `base` or to show a file it holds.
    pub fn content_in(&self, base: &str, path: &str) -> Result<Option<String>, String> {
        let listed = self.run(&["ls-tree", "--name-only", "-z", "--end-of-options", base, "--", path])?;
        if listed.is_empty() {
            return Ok(None);
        }
        self.run(&["show", "--end-of-options", &format!("{base}:./{path}")]).map(Some)
    }

    /// Changed line numbers of every file compared line by line with `base`. A file absent
    /// from the answer (untracked, binary, unusual name) is to be taken as wholly changed.
    ///
    /// # Errors
    ///
    /// Git refusing the comparison.
    pub fn changed_lines(&self, base: &str) -> Result<BTreeMap<String, ChangedLines>, String> {
        let diff = self.compared(&[
            "--unified=0",
            "--no-renames",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--relative",
            base,
            "--",
        ])?;
        Ok(parsed(&diff))
    }

    /// Checks that `revision` names a commit.
    ///
    /// # Errors
    ///
    /// An unknown revision.
    pub fn verify(&self, revision: &str) -> Result<(), String> {
        let commit = format!("{revision}^{{commit}}");
        self.run(&["rev-parse", "--verify", "--quiet", "--end-of-options", &commit])
            .map(drop)
            .map_err(|_| format!("git failed: unknown reference `{revision}`"))
    }

    /// Files under the project in `revision`, each with the identifier of its content.
    ///
    /// # Errors
    ///
    /// Git refusing the listing.
    pub fn tree(&self, revision: &str) -> Result<BTreeMap<String, String>, String> {
        let listing = self.run(&["ls-tree", "-r", "-z", "--end-of-options", revision])?;
        Ok(listing
            .split('\0')
            .filter_map(|entry| {
                let (state, path) = entry.split_once('\t')?;
                let mut state = state.split(' ').skip(1);
                (state.next() == Some("blob")).then(|| (path.to_owned(), state.next().unwrap_or_default().to_owned()))
            })
            .collect())
    }

    /// Bytes of `path`, which `revision` holds.
    ///
    /// # Errors
    ///
    /// Git failing.
    pub fn bytes_in(&self, revision: &str, path: &str) -> Result<Vec<u8>, String> {
        output(&self.root, &["show", "--end-of-options", &format!("{revision}:./{path}")])
    }

    /// Content of `path`, which `revision` holds.
    ///
    /// # Errors
    ///
    /// Git failing, or content that is not UTF-8.
    pub fn text_in(&self, revision: &str, path: &str) -> Result<String, String> {
        String::from_utf8(self.bytes_in(revision, path)?).map_err(|_| format!("`{path}` in `{revision}` is not UTF-8"))
    }

    fn run(&self, arguments: &[&str]) -> Result<String, String> {
        run(&self.root, arguments)
    }

    /// `git diff` with the files of the working copy as they are: `git` would run the filters that its configuration
    /// names, those of the submodules too, to compare a file whose date changed.
    fn compared(&self, arguments: &[&str]) -> Result<String, String> {
        let mut settings = stopped_programs(&self.root)?;
        settings.push(("core.quotePath".into(), "false"));
        let arguments: Vec<&str> = ["diff", "--ignore-submodules=all", "--no-ext-diff", "--no-textconv"]
            .iter()
            .chain(arguments)
            .copied()
            .collect();
        answered(command(&self.root, &arguments, settings)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// The settings that stop the filters and the hooks named by the configuration of the project. A name is kept as the
/// bytes that git gave: written another way, it would be the name of another filter.
fn stopped_programs(root: &Path) -> Result<Vec<Setting>, String> {
    let keys = output(root, &["config", "--null", "--name-only", "--list"])?;
    let named: BTreeSet<&[u8]> = keys
        .split(|byte| *byte == 0)
        .filter_map(|key| key.get(..key.iter().rposition(|byte| *byte == b'.')?))
        .collect();
    let mut settings = Vec::new();
    for name in named {
        let stops = if name.starts_with(b"filter.") {
            &[("clean", ""), ("process", ""), ("required", "false")][..]
        } else if name.starts_with(b"hook.") {
            &[("enabled", "false")]
        } else {
            continue;
        };
        settings.extend(
            stops.iter().map(|(key, value)| (OsString::from_vec([name, b".", key.as_bytes()].concat()), *value)),
        );
    }
    Ok(settings)
}

/// Changed line numbers of each file of a `git diff --unified=0`.
fn parsed(diff: &str) -> BTreeMap<String, ChangedLines> {
    let mut files: BTreeMap<String, ChangedLines> = BTreeMap::new();
    let (mut path, mut in_header) = (None::<String>, false);
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            (path, in_header) = (None, true);
        } else if let Some(header) = line.strip_prefix("@@ -") {
            in_header = false;
            let Some(path) = &path else { continue };
            let (old, new) = files.entry(path.clone()).or_default();
            let mut ranges = header.split(' ');
            old.extend(ranges.next().iter().flat_map(|range| numbers(range)));
            new.extend(ranges.next().iter().flat_map(|range| numbers(range)));
        } else if in_header {
            // A removed or added line may look like these: only read them before the first hunk.
            let named = line.strip_prefix("--- a/").or_else(|| line.strip_prefix("+++ b/"));
            if let Some(name) = named {
                // Git ends a name holding a space with a tabulation.
                path = Some(name.trim_end_matches('\t').to_owned());
            }
        }
    }
    files
}

/// Line numbers of one side of a hunk header: `12`, `+12,3`, `12,0`.
fn numbers(range: &str) -> BTreeSet<usize> {
    let mut parts = range.trim_start_matches('+').split(',');
    let first: usize = parts.next().and_then(|text| text.parse().ok()).unwrap_or(0);
    let count: usize = parts.next().map_or(1, |text| text.parse().unwrap_or(0));
    (first..first + count).collect()
}

fn listed(output: &str) -> BTreeSet<String> {
    output.split('\0').filter(|path| !path.is_empty()).map(str::to_owned).collect()
}

/// Data folder shared by every worktree of the repository of `root`.
///
/// # Errors
///
/// Git missing, or `root` in no repository.
pub fn common_folder(root: &Path) -> Result<PathBuf, String> {
    let found = run(root, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    Ok(PathBuf::from(found.trim_end_matches('\n')))
}

/// The top of the working copy that holds `folder`, and the common folder of its repository. Only the folders tell it:
/// git gives variables to the programs that its hooks run, and with them it answers for another folder.
#[must_use]
pub fn working_copy(folder: &Path) -> Option<(PathBuf, PathBuf)> {
    let arguments = ["rev-parse", "--path-format=absolute", "--show-toplevel", "--git-common-dir"];
    let mut asked = command(folder, &arguments, Vec::new());
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR"] {
        asked.env_remove(name);
    }
    // A name that is not UTF-8 gives a path that does not exist: the agreement then holds for the folder alone.
    let found = String::from_utf8_lossy(&answered(asked).ok()?).into_owned();
    let mut paths = found.lines();
    // A path that holds a line break cannot be told from two.
    let (top, common) = (paths.next()?, paths.next()?);
    paths.next().is_none().then(|| (PathBuf::from(top), PathBuf::from(common)))
}

fn run(root: &Path, arguments: &[&str]) -> Result<String, String> {
    output(root, arguments).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn output(root: &Path, arguments: &[&str]) -> Result<Vec<u8>, String> {
    answered(command(root, arguments, Vec::new()))
}

/// `git` in `root`, with `settings` that win over the configuration of the project. They go through the environment:
/// `-c` cuts a name at its first `=`, so a filter `a=b` would keep its program.
fn command(root: &Path, arguments: &[&str], mut settings: Vec<Setting>) -> Command {
    // No program that the configuration of the project names.
    settings.extend([("core.fsmonitor".into(), "false"), ("core.hooksPath".into(), "/dev/null")]);
    // Those that the user gives the same way stay.
    let given: usize = std::env::var("GIT_CONFIG_COUNT").ok().and_then(|count| count.parse().ok()).unwrap_or(0);
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_COUNT", (given + settings.len()).to_string());
    for (number, (key, value)) in (given..).zip(settings) {
        command.env(format!("GIT_CONFIG_KEY_{number}"), key).env(format!("GIT_CONFIG_VALUE_{number}"), value);
    }
    // Nor one that brings an object missing from a partial clone: an old git only knows the second.
    command.env("GIT_NO_LAZY_FETCH", "1").env("GIT_ALLOW_PROTOCOL", "");
    command.arg("-C").arg(root).arg("--literal-pathspecs").args(arguments);
    command
}

/// The first git that takes settings from the environment.
const OLDEST: (usize, usize) = (2, 31);

/// Whether the git of this machine takes the settings of [`command`]: one that ignores them would run the programs named
/// by the configuration of the project. Without git, nothing runs. Asked once.
///
/// # Errors
///
/// A git too old, or that does not tell its version.
pub fn protects() -> Result<(), String> {
    static ANSWER: OnceLock<Result<(), String>> = OnceLock::new();
    let ask = || {
        let Ok(output) = Command::new("git").arg("--version").output() else { return Ok(()) };
        let said = String::from_utf8_lossy(&output.stdout);
        let said = said.lines().next().unwrap_or("no version");
        if version_of(said).is_some_and(|version| version >= OLDEST) {
            return Ok(());
        }
        Err(format!(
            "git {}.{} or newer is needed ({said}): an older one runs the programs that the project names; update git",
            OLDEST.0, OLDEST.1
        ))
    };
    ANSWER.get_or_init(ask).clone()
}

/// The two first numbers of `git version 2.31.1`.
fn version_of(said: &str) -> Option<(usize, usize)> {
    let mut numbers = said.strip_prefix("git version ")?.split('.');
    Some((numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?))
}

/// The standard output of `command`, or the first line of its error.
fn answered(mut command: Command) -> Result<Vec<u8>, String> {
    protects()?;
    let Output { status, stdout, stderr } = command.output().map_err(|error| format!("git failed: {error}"))?;
    if status.success() {
        return Ok(stdout);
    }
    let error = String::from_utf8_lossy(&stderr);
    Err(format!("git failed: {}", error.lines().next().unwrap_or("no message")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_in_tells_an_absent_file_from_a_failure() {
        let root = std::env::temp_dir().join(format!("pleamar-lint-git-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.plm"), "let a = 1\n").unwrap();
        for arguments in [
            &["init", "--quiet", "--initial-branch=main"][..],
            &["add", "."],
            &["-c", "user.name=test", "-c", "user.email=test@example.com", "commit", "--quiet", "-m", "x"],
        ] {
            run(&root, arguments).unwrap();
        }
        let repository = Repository::open(&root).unwrap();
        assert_eq!(repository.content_in("main", "src/a.plm"), Ok(Some("let a = 1\n".to_owned())));
        assert_eq!(repository.content_in("main", "src/b.plm"), Ok(None));
        assert!(repository.content_in("no-such-base", "src/a.plm").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn lines_of_each_file_of_a_diff() {
        let diff = "diff --git a/a.luau b/a.luau\n--- a/a.luau\n+++ b/a.luau\n@@ -2 +2,2 @@\n--- a/old\n+++ b/new\n+x\n\
                    diff --git a/b c.plm b/b c.plm\n--- a/b c.plm\t\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-x\n-y\n";
        let found = parsed(diff);
        assert_eq!(found.keys().collect::<Vec<_>>(), ["a.luau", "b c.plm"]);
        assert_eq!(found["a.luau"], (BTreeSet::from([2]), BTreeSet::from([2, 3])));
        assert_eq!(found["b c.plm"], (BTreeSet::from([1, 2]), BTreeSet::new()));
    }
}
