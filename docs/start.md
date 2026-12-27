# Start on a project

For Claude, the first time the skill is used on a project. Three steps, then the usual run.

## 1. The program (once per machine)

In the skill folder:

```sh
cargo --version                    # 1.88 or newer; missing: tell the user to install Rust (https://rustup.rs); do not install it unasked
cargo build --release              # about a minute
vendor/install.sh                  # luau-lsp, luau-compile and ShellCheck, checked by SHA-256; Linux x86_64 and aarch64
```

`vendor/install.sh` downloads these programs (not luau-compile on aarch64: it says how to build it): say so before running it. The lint finds them there, without `PATH`. On another platform, put `luau-lsp` and
`shellcheck` in `PATH`, or leave `shell-check` and `luau-types` out of the configuration.

## 2. The configuration (once per project)

Without `<project>/.pleamar-lint/config.toml` nothing runs. Look at the project first:

```sh
git ls-files '*.plm' '*.luau' '*.sh'          # what there is
git grep -lE '^#!.*\b(sh|bash)\b'             # scripts without the .sh extension
git branch --show-current                     # main branch not called `main`: LINT_BASE=<its name>
```

Write the starting configuration, then adapt it to the project:

```sh
<skill folder>/target/release/pleamar-lint --init    # exit code 2, nothing written, if the file is already there
```

Its text is [starter.toml](../src/model/starter.toml). Remove the rules whose files do not exist, put the real names, and turn
`luau-types` on (it is written as a comment, since it needs the name of the scene).

- `luau-types` needs `pleamar`: in `PATH`, else `PLEAMAR=/path/to/pleamar`; in neither, ask the user where it is. Several scenes: one rule each,
  `[rules.types-bar]` with `kind = "luau-types"`. It asks when files are not in strict mode: ask the user before adding
  `--!strict` or a `.luaurc` ([rules.md](rules.md#luau-types)).
- `scene-check` runs `pleamar --check` on each scene, at each run: add it when nothing else in the project does. It needs
  `pleamar` too ([rules.md](rules.md#scene-check)).
- `shell-check`: leave out what is not `sh` or `bash` with `exclude` (Python, fish). It fails on the errors and warnings of ShellCheck;
  `severity = "info"` adds its remarks, such as the unquoted variables: many are on purpose (a list cut into words).
- Copied code: leave tests out with `exclude` (they repeat on purpose), and folders of independent examples.
- Structure: when the folders show layers (`src/Core`, `src/Controller`...), read which one requires which
  (`git grep -n 'require(' -- '*.luau'`), then propose one rule per direction that must not exist, such as:

  ```toml
  [rules.core-layer]
  kind = "forbidden-pattern"
  files = ["src/Core/**/*.luau"]
  options = { pattern = '''require[ (]*["'`]([./]*/)?src/Controller/''', comment = "--", message = "src/Core/ requires no src/Controller/" }
  ```

  The user decides the direction when the code does not settle it. A project without layers gets no such rule.
- Names: [naming.md](naming.md) holds a starting configuration, all in report mode, with `--plan` for the renames.
- Nothing else by default. `literal-outside-let` and the generic kinds (`rules.md`) carry a convention of the
  project: propose them only when the project already follows it, or when the user asks.

### What fails a run, and what is only reported

A run fails on the rules that find likely mistakes: `whitespace`, `body-shape-property`, `shell-check`,
`unsent-event`, `undeclared-write`, `unused-name`, `suspicious-code` (and `luau-types` once turned on), and on what lets
others act on the machine: `injected-command`, `unsafe-script`, `written-secret`; `missing-permission` and
`refused-argument` find what the engine will refuse, `unknown-name` the keys that never come, `idle-property`
what has no effect where it is written. `accessible-control`,
`missing-keyboard`, `unused-permission` and `unguarded-control` only ask questions, which never fail a run.

The others are written with `report = true`: their faults never fail a run, `pleamar-lint --plan` lists them.
They are matters of quality or of convention, which a project that starts has by the hundred:

- `function-length`, `nesting-depth`;
- copied code: `duplicate-function`, `duplicate-component`, `copied-instruction`, `similar-code-luau`, `similar-code-plm`;
- comments: `comment-language-luau`, `comment-language-plm`, `component-header`, `function-header`;
- `redrawn-shape`, `redrawn-motion`: a shape or an animation written again beside its component;
- `layer-call`: a call that goes up the folders, against the order written in the configuration, else the one that most calls follow;
- `file-dependency`: a `require` that finds no file, files or folders in a circle, an import that serves no scene; it asks about a Luau file that nothing loads and an image that is not there;
- `luau-global`: a project may share names between its files through globals on purpose.

To make one of them fail a run, remove its `report = true` line in `.pleamar-lint/config.toml`:

```toml
[rules.nesting-depth]
files = ["**/*.luau"]
exclude = ["tests/**"]
options = { max_depth = 3 }        # no `report = true`: a fault now fails the run
```

The faults the project already has can then be set aside with `--write-baseline` (below), so that only new ones fail.

## 3. The first run

```sh
<skill folder>/target/release/pleamar-lint --all
```

- A configuration error is one line with its place: fix it and run again.
- Findings: show the user how many, by rule, and the likely real bugs first. Do not fix them all unasked.
- To start from the present state, `--write-baseline` keeps them quiet and reports only new ones
  ([baseline.md](baseline.md)). Ask first: it hides real faults too.
- Commit `.pleamar-lint/` with the project.

From then on: `pleamar-lint` after each edit, as in [SKILL.md](../SKILL.md).
