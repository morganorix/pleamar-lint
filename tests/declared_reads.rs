//! "Declared = read": every file that `ShellCheck`, luau-lsp and `pleamar` open (under `strace -f`) in the
//! project, in the folders above it, or as a configuration file of the user, is among the files that
//! the cache declares it depends on. A lookup of a configuration file that is not there counts too.
//! The tools run as the lint runs them, on a small project. Without `strace`, `pleamar` or a tool the
//! test says so and passes its turn (`tests/verify.sh` requires `strace`); with
//! `PLEAMAR_LINT_REQUIRE_TOOLS` set, it fails.

use pleamar_lint::core::fingerprint::Fingerprints;
use pleamar_lint::model::rule::Configurable;
use pleamar_lint::model::rules::luau_types::LuauTypes;
use pleamar_lint::model::rules::shell_check::ShellCheck;
use pleamar_lint::model::source::Source;
use pleamar_lint::model::tool::ToolRule;
use pleamar_lint::service::cache::Cache;
use pleamar_lint::service::files::project_files;
use pleamar_lint::service::installed_copy::InstalledProject;
use pleamar_lint::service::tools::{Environment, declared_reads, definitions_inputs};
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCENE: &str = "menu.plm";

/// One opening of a file seen by `strace`.
struct Opened {
    path: PathBuf,
    /// Whether the file was there.
    found: bool,
}

/// A tool, the file it checks, and the definitions it is given.
struct Run<'run> {
    name: &'run str,
    tool: &'run dyn ToolRule,
    program: &'run Path,
    path: &'run str,
    definitions: Option<&'run str>,
}

/// Where a program is: the folder given by the variable, else the tools folder of the skill, else `PATH`.
fn find(name: &str, variable: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(variable).filter(|value| !value.is_empty()) {
        let path = PathBuf::from(path);
        let candidate = if path.is_dir() { path.join(name) } else { path };
        return candidate.is_file().then_some(candidate);
    }
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor").join(platform).join(name);
    if own.is_file() {
        return Some(own);
    }
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths).map(|folder| folder.join(name)).find(|candidate| candidate.is_file())
}

/// `path` without `.` and `..`, relative to `root` when it is not absolute.
fn normalized(root: &Path, path: &str) -> PathBuf {
    let joined = root.join(path).to_string_lossy().into_owned();
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    PathBuf::from(format!("/{}", parts.join("/")))
}

/// Runs `program` under `strace -f`, in `root`; the files it opened, and its standard output.
fn trace(program: &Path, arguments: &[String], root: &Path, log: &Path) -> (Vec<Opened>, Vec<u8>) {
    let output = Command::new("strace")
        .args(["-f", "-qq", "-s", "4096", "-e", "trace=open,openat,openat2", "-o"])
        .arg(log)
        .arg(program)
        .args(arguments)
        .current_dir(root)
        .env_remove("LD_PRELOAD")
        .output()
        .expect("strace runs");
    let text = fs::read_to_string(log).expect("strace wrote its log");
    let line = Regex::new(r#"(?:\bopen\(|\bopenat2?\(AT_FDCWD, )"((?:[^"\\]|\\.)*)"([^)]*)\)\s+= (-?\d+)"#).unwrap();
    let opened = text
        .lines()
        .filter_map(|entry| line.captures(entry))
        .filter(|captures| !captures[2].contains("O_DIRECTORY"))
        .map(|captures| Opened { path: normalized(root, &captures[1]), found: !captures[3].starts_with('-') })
        .collect();
    (opened, output.stdout)
}

/// What is read by `tool` on `source` and not declared: each path, with what is wrong.
fn undeclared(
    opened: &[Opened],
    declared: &BTreeSet<PathBuf>,
    root: &Path,
    home: &Path,
    configuration_names: &[&str],
) -> Vec<String> {
    let above: BTreeSet<&Path> = root.ancestors().skip(1).collect();
    // Folders, inside the project, whose configuration files the cache looks for.
    let covered: BTreeSet<&Path> = declared
        .iter()
        .filter_map(|path| path.parent())
        .flat_map(|folder| folder.ancestors().take_while(|candidate| candidate.starts_with(root)))
        .collect();
    let mut failures = BTreeSet::new();
    for file in opened {
        let path = file.path.as_path();
        let parent = path.parent().unwrap_or(path);
        let name = path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let in_project = path.starts_with(root);
        let in_parent = above.contains(parent);
        let in_home = path.starts_with(home)
            && !path.starts_with(home.join(".cache"))
            && (path.starts_with(home.join(".config")) || (parent == home && name.starts_with('.')));
        if !(in_project || in_parent || in_home) || path.is_dir() || declared.contains(path) {
            continue;
        }
        if !file.found {
            // Only the search for a configuration file matters: a module is looked for with many endings.
            if !name.starts_with('.') {
                continue;
            }
            if in_project && configuration_names.contains(&name.as_str()) && covered.contains(parent) {
                continue;
            }
        }
        let wrong = if file.found { "read" } else { "looked for, not there" };
        failures.insert(format!("{} ({wrong})", path.display()));
    }
    failures.into_iter().collect()
}

/// The test passes its turn, unless the tools are required (the checks of GitHub): then it fails.
fn skip(reason: &str) {
    assert!(std::env::var_os("PLEAMAR_LINT_REQUIRE_TOOLS").is_none(), "declared_reads: {reason}");
    eprintln!("declared_reads: {reason}: test skipped");
}

#[test]
fn every_file_the_tools_read_is_declared_by_the_cache() {
    if Command::new("strace").arg("-V").output().is_err() {
        skip("`strace` not found");
        return;
    }
    let (Some(shellcheck), Some(luau_lsp), Some(pleamar)) = (
        find("shellcheck", "PLEAMAR_LINT_VENDOR"),
        find("luau-lsp", "PLEAMAR_LINT_VENDOR"),
        find("pleamar", "PLEAMAR"),
    ) else {
        skip("`shellcheck`, `luau-lsp` or `pleamar` not found");
        return;
    };
    let base = std::env::temp_dir().join(format!("pleamar-lint-declared-{}", std::process::id()));
    let store = std::env::temp_dir().join(format!("pleamar-lint-declared-{}-store", std::process::id()));
    let root = base.join("project");
    let _ = fs::remove_dir_all(&base);
    for (path, text) in [
        ("bin/a.sh", "#!/bin/sh\n. ./lib.sh\necho \"$value\"\n"),
        ("lib.sh", "value=1\n"),
        (".luaurc", "{}\n"),
        (
            SCENE,
            "scene Menu {\n    surface { size: 300, 60; anchor: top; margin: 60; screens: \"HDMI-A-1\" }\n    event go\n}\n",
        ),
        ("menu.luau", "return {}\n"),
        ("src/a.luau", "--!strict\nlocal module = require(\"./module\")\nemit(\"go\")\n"),
        ("src/module.luau", "return {}\n"),
    ] {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    fs::create_dir_all(&store).unwrap();
    let root = fs::canonicalize(&root).unwrap();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let files = project_files(&root).unwrap();
    let cache = Cache::new(&store);
    let environment = Environment {
        root: &root,
        project: &files,
        storage: &cache,
        use_outputs: false,
        use_definitions: false,
        fingerprints: &Fingerprints::default(),
        installed: &InstalledProject::default(),
    };
    let read = |path: &str| fs::read_to_string(root.join(path)).unwrap();

    let mut failures = Vec::new();

    // `pleamar` writes the definitions: the scene, the other scenes and the logic next to it.
    let scene_arguments = vec!["--luau-types".to_owned(), format!("./{SCENE}")];
    let (opened, definitions) = trace(&pleamar, &scene_arguments, &root, &store.join("pleamar.strace"));
    let declared: BTreeSet<PathBuf> =
        definitions_inputs(SCENE, &files).into_iter().map(|path| root.join(path)).collect();
    failures
        .extend(undeclared(&opened, &declared, &root, &home, &[]).into_iter().map(|line| format!("pleamar: {line}")));
    let definitions_file = store.join("definitions.luau");
    fs::write(&definitions_file, &definitions).unwrap();

    let shell: ShellCheck = ShellCheck::configured(toml::from_str("").unwrap()).unwrap();
    let luau: LuauTypes = LuauTypes::configured(toml::from_str(&format!("scene = \"{SCENE}\"")).unwrap()).unwrap();
    let definitions_argument = definitions_file.display().to_string();
    let runs = [
        Run { name: "shellcheck", tool: &shell, program: &shellcheck, path: "bin/a.sh", definitions: None },
        Run {
            name: "luau-lsp",
            tool: &luau,
            program: &luau_lsp,
            path: "src/a.luau",
            definitions: Some(&definitions_argument),
        },
    ];
    for Run { name, tool, program, path, definitions: definitions_path } in runs {
        let text = read(path);
        let source = Source { path, text: &text };
        let arguments = tool.arguments(path, &text, definitions_path);
        let (opened, _) = trace(program, &arguments, &root, &store.join(format!("{name}.strace")));
        let mut declared: BTreeSet<PathBuf> = declared_reads(tool, &environment, &source).into_iter().collect();
        declared.insert(root.join(path));
        failures.extend(
            undeclared(&opened, &declared, &root, &home, tool.configuration_names())
                .into_iter()
                .map(|line| format!("{name}: {line}")),
        );
    }
    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&store);
    assert!(failures.is_empty(), "read by a tool and not declared by the cache:\n{}", failures.join("\n"));
}
