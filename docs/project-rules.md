# Rules of a project

A rule that only one project needs is written in that project, in Rust, as a small crate next to its
configuration: `<project>/.pleamar-lint/rules/`. Its rules run like those of the program: same table in
`config.toml`, same one-line output, same exceptions, same cache, same scope.

## How it runs

Running `pleamar-lint` on a project with such a crate runs the code of that project (its `build.rs`, its
binary): do not run it on a project you do not trust.

- When `rules/Cargo.toml` exists next to the configuration file, `pleamar-lint` builds the crate with
  `nice -n 19 cargo build --release -j 2`, then runs its binary with the same arguments and variables: the output
  and exit code are those of that binary.
- The build goes to `<git common folder>/pleamar-lint/<crate>/` of the project (inside `.git`, never
  tracked); without git, to `$XDG_CACHE_HOME/pleamar-lint/<crate>/`, else `$HOME/.cache/pleamar-lint/<crate>/`.
  `<crate>` is a fingerprint of the crate path: two worktrees never share a build.
- That cache folder is created with mode 0700. One that belongs to another user, or is open to others, stops
  the run: one line, exit code 2.
- A crate modified while it is built is not recorded as built: one `pleamar-lint: warning: …` line, and the next
  run builds it again.
- A crate that depends on an older `pleamar-lint`, which does not know `--format`, stops a run given this option:
  one line that says to update the dependency, exit code 2.
- The binary must end with exit code 0, 1 or 2; any other end (a panic, a signal) is one line
  `pleamar-lint: error: project rules: …`, exit code 2.
- It is built again only when a file of the crate, or `pleamar-lint` itself, changed since the last build: once
  built, a run costs the same as without project rules.
- A crate that does not build stops the run: one line `pleamar-lint: error: project rules: build failed: ...`
  (the first error of cargo), exit code 2.
- The binary contains the program: a changed crate changes it, so the cache of clean results is not reused and the
  scope is everything for that run ([scope.md](scope.md)).

## The crate

- `Cargo.toml`: a binary named `pleamar-lint-rules`, a dependency on `pleamar-lint` (by path or version), and an
  empty `[workspace]` table, so that the crate stands alone.
- Its `main` gives its kinds to `pleamar_lint::project::main`. A project kind may not have the name of a kind of
  the program.
- It uses only `pleamar_lint::project`:

| Item | Use |
|---|---|
| `Rule` | `check(text)`: findings of one file; or `several_files` and `check_files(files)` to compare files; `needs_references` and `check_with(text, references)` to judge a file against its `references` |
| `Configurable` | `Options` (its `[rules.<name>.options]` table, read with `serde`) and `configured(options)`: a missing option is an `Err` with a few words |
| `Rule::cache_inputs()` | optional: what the rule reads besides its files (see below) |
| `Rule::level()` | optional: the level of the rule (`Level::Critical`, `High`, `Medium`, `Low`), `Medium` by default; the `level` setting of the configuration replaces it ([config.md](config.md)) |
| `Level` | the levels, for `Rule::level()` |
| `Source` | one file given to a rule: `path` (from the project root) and `text` |
| `LineFinding` | `LineFinding::new(line, message)`: a sure fault; `LineFinding::doubt(line, message)`: a doubt; line from 1 |
| `numbered_lines(text)` | lines of a text, numbered from 1 |
| `NoOptions` | options of a rule that has none |
| `kind::<R>(name)`, `Kind` | a kind of rule, for `main` |
| `main(&[Kind])` | the whole program, with these kinds besides its own |

## Several rules at once

The rules run at the same time, and the same rule may be called for several files at once. How many follows the machine,
read at each run: all its threads but as many as one real core runs, so 6 on 4 cores of two threads, 3 on 4 cores of one.
Where the system does not tell the real cores (only Linux does), one thread is left. With two threads, both work.

- A rule is `Send + Sync`: a crate whose rule keeps an `Rc`, a `Cell` or a `RefCell` no longer builds. Use an `Arc`, an
  atomic, a `OnceLock` or a `Mutex` instead; most rules only keep their options and have nothing to change.
- A rule that writes a temporary file gives it a name of its own at each call: the process number is not enough.
- A rule runs on a thread with a stack of 2 MB: a very deep recursion needs a loop, or a thread of its own.
- `taskset -c 0 pleamar-lint` keeps everything on one core, for a machine that must not be loaded.

## Faults and doubts

A rule that cannot tell returns `LineFinding::doubt(line, message)` instead of staying silent. The message says what
is known and ends with a question. A doubt is shown as `to verify (level): …`, does not change the exit code and is
silenced by `allow` ([config.md](config.md), "Doubts"). Build a `LineFinding` with `new` or `doubt`, never field by
field: it has private fields.

## Cache of a rule comparing several files

A rule that checks one file is remembered clean per file content. A rule comparing several files
(`several_files`) is remembered clean only if it **asks for it**: `fn cache_inputs(&self) -> Option<Vec<String>>`
returns `None` by default, which means "I may read anything" (a program, a variable, the clock), so the rule runs at
every pass. Returning `Some(parts)` promises that the result depends only on the files it is given, its references,
its options and these `parts` (one text per other input: the content or version of the external program, the value
of the variable). `Some(Vec::new())` says there is nothing else. This is the safest choice: a rule that launches an
external program without declaring it is never cached wrongly; the price is one run per pass until it declares.
The default method means a crate need not write it. More: [scope.md](scope.md#rules-comparing-several-files).

## Baseline

`.pleamar-lint/baseline.toml` is read by the binary of the project like by `pleamar-lint`, so the findings of project
rules are noted, muted or reported stale the same way, and `--write-baseline` goes through the same binary
([baseline.md](baseline.md)).

## Example

`.pleamar-lint/rules/Cargo.toml`:
```toml
[package]
name = "pleamar-lint-rules"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
pleamar-lint = { path = "/path/to/pleamar-lint" }
serde = { version = "1", features = ["derive"] }

[workspace]
```
`.pleamar-lint/rules/src/main.rs`:
```rust
use pleamar_lint::project::{Configurable, LineFinding, Rule, kind, main as run, numbered_lines};
use serde::Deserialize;
use std::process::ExitCode;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoTodoOptions {
    word: String,
}

struct NoTodo {
    word: String,
}

impl Configurable for NoTodo {
    type Options = NoTodoOptions;

    fn configured(options: NoTodoOptions) -> Result<Self, String> {
        if options.word.is_empty() { Err("option `word` is missing".to_owned()) } else { Ok(Self { word: options.word }) }
    }
}

impl Rule for NoTodo {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        numbered_lines(text)
            .filter(|(_, line)| line.contains(&self.word))
            .map(|(number, _)| LineFinding::new(number, format!("`{}` left in the code", self.word)))
            .collect()
    }
}

fn main() -> ExitCode {
    run(&[kind::<NoTodo>("no-todo")])
}
```
`.pleamar-lint/config.toml`:
```toml
[rules.no-todo]
files = ["src/**/*.plm"]
options = { word = "TODO" }
```
Faulty: `label: "Hello" // TODO` gives `src/Root.plm:3: no-todo: `TODO` left in the code`. A whole example
project: `tests/fixtures/project/`.
