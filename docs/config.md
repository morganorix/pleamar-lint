# Configuration

Each project keeps its configuration in `<project>/.pleamar-lint/config.toml`; `--config FILE` gives another one.
Nothing specific to a project is written in the program.

```toml
[rules.<rule>]
kind = "forbidden-pattern"     # optional, default: the name of the rule (rules.md)
enabled = true                 # optional, default true
files = ["src/**/*.plm"]       # required, not empty: patterns of the files the rule reads
exclude = ["tests/old.plm"]    # optional: patterns left out among `files`
references = ["src/list.plm"]  # optional: files the rule reads to judge the others (scope.md)

[rules.<rule>.options]         # optional: options of the rule (see rules.md)

[[scope.links]]                # optional: links that names do not show (scope.md)
from = "src/View/Page/*.plm"
also = ["menu.plm"]
```

- **Name and kind.** Without `kind`, the name of the table is the kind (`[rules.whitespace]`). With `kind`, the
  name is free (lower-case letters, digits and `-`, not `exception` or `baseline`): it is the name written in findings and in
  exceptions, so a project may declare several rules of one kind (`[rules.colors]`, `[rules.glyphs]`). An unknown
  kind, or a missing required option, stops the run with exit code 2.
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

- **Old markers of the menu.** `pleamar-lint` reads only its own exception form; the old `lint:` comments of the
  menu are to be rewritten (the skill does not learn them):

  | Old marker | Exception to write instead |
  |---|---|
  | `// lint: colonnes` (a number outside `let`) | `// pleamar-lint: allow literal-outside-let -- column count of the grid` |
  | `-- lint: texte brut (sigle)` (a text glued by `..`) | `-- pleamar-lint: allow glued-texts -- raw text (an acronym, not translated)` |

  The marker goes on the line of the finding or on the line above; the name is the one of the rule in the
  configuration (`[rules.glued-texts]`), and the reason after `--` is required.

The rules and their options: [rules.md](rules.md). Rules of the project itself: [project-rules.md](project-rules.md).
