//! What publishing relies on: the workflows of GitHub, the script that checks a tag, the installation
//! on aarch64 and the editor configurations of `docs/editors.md`.

mod common;

use common::text;
use pleamar_lint::core::fingerprint::fingerprint;
use regex::Regex;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn read(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

/// A folder of the test, empty.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pleamar-lint-publication-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// `(exit code, standard output, error output)`.
fn outcome(command: &mut Command) -> (i32, String, String) {
    let output = command.output().unwrap();
    (output.status.code().unwrap(), text(&output.stdout), text(&output.stderr))
}

/// The lines of the `run:` blocks and commands of a workflow.
fn commands(workflow: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut block: Option<usize> = None;
    for line in workflow.lines() {
        let indent = line.len() - line.trim_start().len();
        if block.is_some_and(|depth| line.trim().is_empty() || indent > depth) {
            found.push(line.trim());
            continue;
        }
        block = None;
        let key = line.trim_start().trim_start_matches("- ");
        match key.strip_prefix("run:").map(str::trim) {
            Some("|") => block = Some(line.len() - key.len()),
            Some(command) => found.push(command),
            None => {}
        }
    }
    found
}

#[test]
fn workflows_pin_official_actions_and_declare_their_rights() {
    let pinned = Regex::new(r"^actions/[a-z-]+@[0-9a-f]{40} # v\d+\.\d+\.\d+$").unwrap();
    for path in [".github/workflows/check.yml", ".github/workflows/release.yml"] {
        let workflow = read(path);
        assert!(workflow.contains("\npermissions:\n  contents: read\n"), "{path}");
        let used: Vec<&str> = workflow
            .lines()
            .filter_map(|line| line.trim_start().trim_start_matches("- ").strip_prefix("uses: "))
            .collect();
        assert!(!used.is_empty(), "{path}");
        for action in used {
            assert!(action.starts_with("./") || pinned.is_match(action), "{path}: {action}");
        }
        // A value from outside (a tag, a branch name) reaches a command through `env` only.
        let commands = commands(&workflow);
        assert!(!commands.is_empty(), "{path}");
        for command in commands {
            assert!(!command.contains("${{"), "{path}: {command}");
        }
    }
    assert!(!read(".github/workflows/check.yml").contains("write"));
    let release = read(".github/workflows/release.yml");
    assert_eq!(release.matches("contents: write").count(), 1);
    let publish = release.split_once("\n  publish:\n").unwrap().1;
    assert!(publish.contains("contents: write") && publish.contains("gh release create"), "{publish}");
}

#[test]
fn the_checks_of_github_are_those_of_verify_and_skip_no_test() {
    let check = read(".github/workflows/check.yml");
    assert!(commands(&check).contains(&"tests/verify.sh"), "{check}");
    assert!(check.contains("PLEAMAR_LINT_REQUIRE_TOOLS: \"1\""));
    assert!(read(".github/workflows/release.yml").contains("uses: ./.github/workflows/check.yml"));
    assert!(read("tests/verify.sh").contains("cargo test -- --include-ignored"));
}

/// Runs the check of a tag on a project of this `Cargo.toml` and `CHANGELOG.md`.
fn release_check(tag: &str, root: &Path) -> (i32, String, String) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/release-check.sh");
    outcome(Command::new(script).arg(tag).arg(root))
}

#[test]
fn a_tag_passes_only_with_its_version_and_its_dated_section() {
    let root = folder("tag");
    let manifest = "[package]\nname = \"a\"\nversion = \"1.2.0\"\n[dependencies.b]\nversion = \"9\"\n";
    fs::write(root.join("Cargo.toml"), manifest).unwrap();
    let changelog = "# Changelog\n\n## [1.2.0] - 2026-12-23\n\n### Added\n\n- New.\n\n## [1.1.0]\n\n- Old.\n\n\
        [1.2.0]: https://example.invalid\n";
    fs::write(root.join("CHANGELOG.md"), changelog).unwrap();
    let (code, notes, error) = release_check("v1.2.0", &root);
    assert_eq!(code, 0, "{error}");
    assert!(notes.contains("- New.") && !notes.contains("Old") && !notes.contains("example"), "{notes}");
    for tag in ["v1.2.1", "1.2.0", "v9"] {
        let (code, notes, error) = release_check(tag, &root);
        assert_eq!((code, notes.as_str()), (1, ""), "{tag}");
        assert!(error.contains("differs from v1.2.0"), "{error}");
    }
    for undated in ["Unreleased", "2026", "soon 2026-12-23"] {
        fs::write(root.join("CHANGELOG.md"), changelog.replace("2026-12-23", undated)).unwrap();
        let (code, notes, error) = release_check("v1.2.0", &root);
        assert_eq!((code, notes.as_str()), (1, ""), "{undated}");
        assert!(error.contains("has no date"), "{error}");
    }
    for without in ["# Changelog\n\n## [1.1.0]\n\n- Old.\n", "## [1.2.0]\n\n## [1.1.0]\n\n- Old.\n"] {
        fs::write(root.join("CHANGELOG.md"), without).unwrap();
        let (code, _, error) = release_check("v1.2.0", &root);
        assert_eq!(code, 1, "{without}");
        assert!(error.contains("no section [1.2.0]"), "{error}");
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_changelog_has_the_section_of_the_version() {
    let tag = format!("v{}", env!("CARGO_PKG_VERSION"));
    let (code, _, error) = release_check(&tag, Path::new(env!("CARGO_MANIFEST_DIR")));
    // Until the version is published, its section waits for its date.
    assert!(code == 0 || error.contains("has no date"), "{error}");
}

/// A program of the test in `folder`, that runs `body`.
fn program(folder: &Path, name: &str, body: &str) {
    let path = folder.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Puts in `mirror` an archive holding `inside`, at `release`; its SHA-256.
fn archive(folder: &Path, mirror: &Path, release: &str, inside: &str) -> String {
    let content = folder.join("content");
    fs::create_dir_all(content.join(inside).parent().unwrap()).unwrap();
    fs::write(content.join(inside), release).unwrap();
    let path = mirror.join(release);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let packer = if Path::new(release).extension().is_some_and(|extension| extension == "zip") {
        ["zip", "-q"]
    } else {
        ["tar", "-czf"]
    };
    let made = Command::new(packer[0]).arg(packer[1]).arg(&path).arg(inside).current_dir(&content).status().unwrap();
    assert!(made.success());
    fingerprint(&fs::read(path).unwrap())
}

/// Runs a copy of `vendor/install.sh`, with these fingerprints, on a machine that says it is `machine`.
fn install_on(machine: &str, folder: &Path, pinned: &[(&str, &str)]) -> (i32, String, String) {
    let mut script = read("vendor/install.sh");
    for (variable, found) in pinned {
        let line = Regex::new(&format!("(?m)^{variable}=[0-9a-f]{{64}}$")).unwrap();
        assert!(line.is_match(&script), "{variable}");
        script = line.replace(&script, format!("{variable}={found}")).into_owned();
    }
    fs::write(folder.join("install.sh"), script).unwrap();
    let programs = folder.join("programs");
    fs::create_dir_all(&programs).unwrap();
    program(&programs, "uname", &format!("if [ \"$1\" = -s ]; then echo Linux; else echo {machine}; fi"));
    let path = format!("{}:{}", programs.display(), std::env::var("PATH").unwrap());
    let mirror = format!("file://{}", folder.join("mirror").display());
    outcome(Command::new("sh").arg(folder.join("install.sh")).env("PATH", path).env("VENDOR_MIRROR", mirror))
}

#[test]
fn aarch64_gets_every_tool_published_for_it_and_is_told_of_the_other() {
    let folder = folder("aarch64");
    let mirror = folder.join("mirror");
    let lsp = archive(
        &folder,
        &mirror,
        "JohnnyMorganz/luau-lsp/releases/download/1.71.0/luau-lsp-linux-arm64.zip",
        "luau-lsp",
    );
    let shellcheck = archive(
        &folder,
        &mirror,
        "koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.aarch64.tar.gz",
        "shellcheck-v0.12.0/shellcheck",
    );
    let pinned = [("LUAU_LSP_AARCH64_SHA256", lsp.as_str()), ("SHELLCHECK_AARCH64_SHA256", shellcheck.as_str())];
    let (code, shown, error) = install_on("aarch64", &folder, &pinned);
    assert_eq!(code, 0, "{shown}{error}");
    for tool in ["luau-lsp", "shellcheck"] {
        assert!(folder.join("linux-aarch64").join(tool).is_file(), "{tool}: {shown}");
    }
    assert!(!folder.join("linux-aarch64/luau-compile").exists() && !folder.join("linux-x86_64").exists());
    assert!(shown.contains("luau-compile 0.749: not installed") && shown.contains("Luau.Compile.CLI"), "{shown}");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn another_machine_is_refused_and_x86_64_keeps_its_archives() {
    let folder = folder("platforms");
    let (code, _, error) = install_on("riscv64", &folder, &[]);
    assert_eq!(code, 1);
    assert!(error.contains("only linux-x86_64 and linux-aarch64"), "{error}");
    let (code, _, error) = install_on("x86_64", &folder, &[]);
    assert_eq!(code, 1, "the mirror is empty");
    assert!(error.contains("/1.71.0/luau-lsp-linux-x86_64.zip"), "{error}");
    fs::remove_dir_all(&folder).unwrap();
}

/// The patterns of the problem matchers of VS Code, read in `docs/editors.md`, with their severity.
fn problem_patterns() -> Vec<(String, Regex)> {
    let document = read("docs/editors.md");
    let severity = Regex::new(r#""severity": "(\w+)""#).unwrap();
    let pattern = Regex::new(r#""regexp": "(.+)","#).unwrap();
    let severities = severity.captures_iter(&document).map(|found| found[1].to_owned());
    // In JSON, each `\` of the pattern is written twice.
    let patterns = pattern.captures_iter(&document).map(|found| Regex::new(&found[1].replace(r"\\", r"\")).unwrap());
    severities.zip(patterns).collect()
}

#[test]
fn the_patterns_for_vs_code_read_the_output_of_the_program() {
    let patterns = problem_patterns();
    assert_eq!(patterns.len(), 2);
    let project = folder("editors");
    fs::create_dir_all(project.join(".pleamar-lint")).unwrap();
    let configuration = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\n\
        [rules.undeclared-write]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n";
    fs::write(project.join(".pleamar-lint/config.toml"), configuration).unwrap();
    fs::create_dir_all(project.join("bin")).unwrap();
    fs::write(project.join("bin/a.sh"), "echo a \n").unwrap();
    fs::write(project.join("a.plm"), "fact b = 1\n").unwrap();
    // A name written at run time: a doubt.
    fs::write(project.join("b.luau"), "fact[\"w\" .. n] = 1\n").unwrap();
    let (code, shown, _) = outcome(Command::new(env!("CARGO_BIN_EXE_pleamar-lint")).arg("--all").current_dir(&project));
    assert_eq!(code, 1, "{shown}");
    let mut matched = Vec::new();
    for line in shown.lines() {
        for (severity, pattern) in &patterns {
            if let Some(found) = pattern.captures(line) {
                matched.push(format!("{severity} {} {} {}", &found[1], &found[2], &found[3]));
            }
        }
    }
    assert_eq!(matched, ["error bin/a.sh 1 whitespace", "warning b.luau 1 undeclared-write"]);
    fs::remove_dir_all(&project).unwrap();
}
