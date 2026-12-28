# Configuration

Each project keeps its configuration in `<project>/.pleamar-lint/config.toml`; `--config FILE` gives another one.
Nothing specific to a project is written in the program.
`pleamar-lint --structure` also judges the file, as information only ([structure.md](structure.md#the-configuration)).

```toml
[project]
ignore = ["build", "**/notes"]  # optional: folders and files never read

[[project.installed]]          # optional: a folder that is copied elsewhere at installation
from = "widgets"
to = "shell"

[rules.<rule>]
kind = "forbidden-pattern"     # optional, default: the name of the rule (rules.md)
enabled = true                 # optional, default true
report = false                 # optional, default false: see "Report mode" below
level = "high"                 # optional, default given by the rule: see "Levels" below
files = ["src/**/*.plm"]       # required, not empty: patterns of the files the rule reads
exclude = ["tests/old.plm"]    # optional: patterns left out among `files`
references = ["src/list.plm"]  # optional: files the rule reads to judge the others (scope.md)

[rules.<rule>.options]         # optional: options of the rule (see rules.md), such as the order of the folders

[[scope.links]]                # optional: links that names do not show (scope.md)
from = "src/View/Page/*.plm"
also = ["menu.plm"]
```

- **Ignored.** A folder or a file that matches a pattern of `[project] ignore` is never read: not by the check,
  not by `--rename`, not by the proofs. The patterns are those of `files`, relative to the project root: `notes`
  is the folder at the root, `**/notes` any folder of that name. A folder takes all it holds with it. The check
  also leaves out what git ignores (`.gitignore`); without git, only `ignore` does.
  A template (`size: {{W}}, {{H}}`, filled by a program) is no scene yet: leave it out here.
- **Installed.** The files of `from` are copied into `to` when the project is installed, and write their paths for
  that place: with the table above, `import "lib/kit.plm"` in `widgets/clock.plm` finds `shell/lib/kit.plm`. Both are
  folders from the root of the project (`.` is the root, for `to` only; no pattern, no `..`); `to` need not exist. A
  path is first looked for from where the file is kept, then from where it is installed. It counts for `import`,
  `include`, `mount`, `require` and the images, and the other way too: a scene of `shell` finds `clock.plm`. Write one
  table per folder; two folders installed in the same place see each other. A `from` that holds no file, those of
  `ignore` left out, stops a check of the project with exit code 2; a check of some files only and `--structure` do
  not look at it. The programs of `scene-check`, `luau-types` and `shell-check` are run on a temporary copy of the
  project where these folders are installed, removed at the end. They judge a file at each
  place it takes, or at its own when other files are already there. What they find is told on the file of the project,
  with the place when the first one does not have the fault. `luau-types` checks a file with the events of its scene at
  the nearest place, or at each place when none is nearer; a scene that `pleamar` refuses at one place stops the rule,
  and the place is told.
- **Name and kind.** Without `kind`, the name of the table is the kind (`[rules.whitespace]`). With `kind`, the
  name is free (lower-case letters, digits and `-`, not `exception`, `baseline` or `syntax`): it is the name written in findings and in
  exceptions, so a project may declare several rules of one kind (`[rules.colors]`, `[rules.glyphs]`). An unknown
  kind, or a missing required option, stops the run with exit code 2.
- **Levels.** Each rule has a level, which `level` replaces: `critical` (it crashes or does not work when run),
  `high` (a wrong result, or a likely trap), `medium` (code hard to maintain), `low` (presentation, quick to fix).
  Any other value stops the run with exit code 2. The findings are printed under one title per level present, the
  most serious first, then by file and line, and the last line counts them by level
  (`pleamar-lint: 7 findings (2 critical, 1 high, 4 low; 87 rules)`). The findings of the linter itself
  (`exception`, `baseline`) are `medium`; what is badly written (`syntax`) is `critical`. The level changes neither the exit code (any finding gives 1) nor the
  baseline. The default of each rule: [rules.md](rules.md#levels). `level` is not the `severity` option of
  `shell-check`, which chooses what ShellCheck reports.
- **Doubts.** A rule that cannot tell whether something is wrong does not stay silent: it gives what it knows and
  asks. Such a line is `to verify (critical): file:line: rule: message`, the level being that of the rule; its start
  keeps it from being read as a fault (`^[^:]+:[0-9]+: <rule>: `). The doubts come after the faults, the most
  serious first, and before the last line, which counts them: `pleamar-lint: ok (258 files, 87 rules, 3 to verify)`.
  Without any doubt, the output is as before. A doubt never changes the exit code, and enters neither the baseline
  nor `LINT_FAILURES`; it comes back at each run until the code is changed or an `allow` silences it (the `allow`
  then counts as used). When an outside tool fails, the doubts are still printed, without any green line. The doubts
  of a rule in report mode are counted with its faults.
- **Report mode.** With `report = true`, the findings of the rule never change the exit code and are not printed
  one by one: a single last line counts them (`pleamar-lint: 42 in report (naming 30, abbreviation 12): --plan`),
  and nothing is printed when there are none. They are left out of the baseline and of `LINT_FAILURES`; `allow`
  exceptions work as usual. The count covers the scope of the run only.
- **`--plan`.** Writes to the standard output, in Markdown, the faults of the rules in report mode: a summary
  table (rule, faults, files), then per file the line, the current name, the proposed name and the number of files
  holding that name. The doubts come last, under `To verify`. It reads every file, does not use the cache, changes no file, and is refused with `--scope`
  and `--write-baseline`. Exit code 0, or 2 on error. A starting configuration: [naming.md](naming.md).
- **A rule absent from `[rules]` does not run.** `enabled = false` turns a configured rule off.
- **Patterns** are relative to the project root, with `/`: `*` matches any characters inside one folder or file
  name, and a whole `**` segment matches any number of folders (none included). `src/View/Page/*.plm` reads the
  pages but not their sub-folders; `**/*.sh` reads every shell script. `.git` folders and symbolic links are never
  read.
  A pattern with a `.` or `..` segment, or a `**` glued to other text (`src/**.plm`), is refused with exit code 2:
  it would silently match nothing.
- **References.** A rule that judges files against references (`declared-names`) refuses an empty `references`
  list, and a `references` pattern that matches no file of the project stops the run with exit code 2: either
  would leave the rule silent. A `comment` option (or `declaration_comment`) may not be empty, for the same reason.
- **Exception comments** follow the extension (`.plm`: `//`, `.luau`: `--`, `.sh`: `#`). A file without one of
  these extensions whose first line starts with `#!` (such as `bin/run`) takes `#`.
- **Unknown keys are errors**, at every level (rule name, setting, option): a typo stops the run with exit code 2
  and one line, `pleamar-lint: error: <file>:<line>: unknown field ...`, instead of silencing a rule.

The rules and their options: [rules.md](rules.md). Rules of the project itself: [project-rules.md](project-rules.md).
