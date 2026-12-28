# pleamar-lint

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support-FF5E5B?logo=kofi&logoColor=white)](https://ko-fi.com/morganorix)

A [Claude Code](https://claude.com/claude-code) skill that checks the code of a [pleamar](https://github.com/k4ditano/pleamar)
project: scenes (`.plm`), logic (`.luau`) and shell scripts. One line per fault, only on what changed, so that Claude
checks its work often without spending many tokens.

## Install

Needs Linux (x86_64 or aarch64), git 2.31 or later and `pleamar`, then either [Rust](https://rustup.rs) 1.88 or newer to build the
program, or a published program.

```sh
git clone https://github.com/morganorix/pleamar-lint ~/.claude/skills/pleamar-lint
```

Then, in your project, ask Claude: "set up pleamar-lint on this project". It builds the program, writes a starting
configuration for your files and shows what it finds ([docs/start.md](docs/start.md)).

The tools it runs, luau-lsp, luau-compile and ShellCheck, are installed by `vendor/install.sh`, each checked by its
SHA-256; on aarch64, luau-compile has to be built ([vendor/README.md](vendor/README.md)).

### With a published program

When a version is on the [releases page](https://github.com/morganorix/pleamar-lint/releases), its program can be used
instead of building. It is static: it needs no particular version of the distribution. In the skill folder, with the
tag of that version in place of `vX.Y.Z`:

```sh
tag=vX.Y.Z
name=pleamar-lint-$tag-linux-$(uname -m)
git checkout "$tag"
download=$(mktemp -d)
for file in "$name.tar.gz" "$name.tar.gz.sha256"; do
    curl --fail --location --output "$download/$file" \
        "https://github.com/morganorix/pleamar-lint/releases/download/$tag/$file"
done
(cd "$download" && sha256sum --check "$name.tar.gz.sha256") &&
    mkdir -p target/release &&
    tar -xzf "$download/$name.tar.gz" -C target/release --strip-components=1 "$name/pleamar-lint"
```

Rules written for your project in Rust still need Rust.

## What it checks

The norms and good practices behind it, and what checks each one today: [docs/practices.md](docs/practices.md).

- Types of the logic against the real names of the scene (luau-lsp), and shell scripts (ShellCheck).
- Global variables, numbers outside `let`, stray spaces ([docs/rules.md](docs/rules.md)).
- The conventions of your project, described in its configuration ([docs/config.md](docs/config.md)) or written as small
  Rust rules ([docs/project-rules.md](docs/project-rules.md)).
- A starting configuration for a new project: `--init` ([docs/start.md](docs/start.md)). Likely mistakes fail a run;
  quality rules are only reported until the project makes them blocking.
- Luau that does nothing or is most likely wrong: `a = a`, empty blocks, `x / 0`, and on request unused
  parameters ([docs/rules.md](docs/rules.md)).
- Functions too long and blocks too deep in the Luau ([docs/rules.md](docs/rules.md)).
- Shapes and animations written again beside the component that carries them ([docs/rules.md](docs/rules.md)).
- Calls that go up the folders, against the order written in the configuration, else the one that most calls follow ([docs/rules.md](docs/rules.md#layer-call)).
- A `require` that finds no file, Luau files or folders in a circle, an import that serves no scene
  ([docs/rules.md](docs/rules.md#file-dependency)).
- Security, for what a text shows: a value from outside in a command, a secret written in the project, a download run as
  it comes, a permission that nothing uses ([docs/rules.md](docs/rules.md#injected-command)).
- The map of a project, its pieces and who calls them, and whether its common values (colours, durations, text
  sizes) have names, which drawings and animations are written several times, and the step to take, names first,
  then a component for each copied drawing, assembled pieces, long files holding several pages:
  `--structure` ([docs/structure.md](docs/structure.md)).
  It also judges the project's `config.toml`, as information only.
- Correction of what can be proven (end spaces, useless exceptions, statements sharing a line): `--fix [--dry-run]`
  ([docs/fix.md](docs/fix.md)).
- Renaming from a map, all or nothing: `--rename MAP [--dry-run]` ([docs/rename.md](docs/rename.md)).
- Proof that only names changed: `--same-names BASE[..AFTER]`.
- Proof that the Luau compiles to the same instructions: `--same-logic BASE[..AFTER]`.
- Proof that only comments changed: `--same-code BASE[..AFTER]`.
- In Neovim and VS Code, without an extension ([docs/editors.md](docs/editors.md)).
- Output for programs: `--format json`, or `--format github` for annotations in GitHub Actions
  ([docs/output.md](docs/output.md)).
- Folders and files never read: `[project] ignore` in `config.toml`; what git ignores is left out too.
- Files copied elsewhere at installation: `[[project.installed]]` says where they will live ([docs/config.md](docs/config.md)).
- Faults already there can be noted, so that only new ones are reported ([docs/baseline.md](docs/baseline.md)).

It also runs without Claude: [SKILL.md](SKILL.md) gives the commands. To work on it: `tests/verify.sh` runs every check.

What only shows once drawn is not judged here: texts over each other or cut, weak contrast, uneven margins and alignments.
The engine measures them on the real picture: `pleamar --layout SCENE`.

## Support

If pleamar-lint helps you, you can support it:

[![Support me on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/morganorix)

MIT licence. ShellCheck (GPLv3) and luau-lsp (MIT) are separate programs, downloaded from their own releases.
