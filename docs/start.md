# Start on a project

For Claude, the first time the skill is used on a project. Three steps, then the usual run.

## 1. The program (once per machine)

In the skill folder:

```sh
cargo --version                    # 1.88 or newer; missing: tell the user to install Rust (https://rustup.rs); do not install it unasked
cargo build --release              # about a minute
vendor/install.sh                  # luau-lsp and ShellCheck, checked by SHA-256; Linux x86_64 only
```

`vendor/install.sh` downloads two programs: say so before running it. The lint finds them there, without `PATH`. On another platform, put `luau-lsp` and
`shellcheck` in `PATH`, or leave `shell-check` and `luau-types` out of the configuration.

## 2. The configuration (once per project)

Without `<project>/.pleamar-lint/config.toml` nothing runs. Look at the project first:

```sh
git ls-files '*.plm' '*.luau' '*.sh'          # what there is
git grep -lE '^#!.*\b(sh|bash)\b'             # scripts without the .sh extension
git branch --show-current                     # main branch not called `main`: LINT_BASE=<its name>
```

Write this, keeping only the rules whose files exist, with the real names:

```toml
[rules.whitespace]
files = ["**/*.plm", "**/*.luau", "**/*.sh"]

[rules.luau-global]
files = ["**/*.luau"]

# Properties the engine ignores. `pleamar --version` older than 0.9.0-exp.12: add `options = { show_is_ignored = true }`.
[rules.body-shape-property]
files = ["**/*.plm"]

# One rule per scene: `files` are the Luau files that scene loads.
[rules.luau-types]
files = ["menu.luau", "src/**/*.luau"]
options = { scene = "menu.plm" }

[rules.shell-check]
files = ["**/*.sh", "bin/*"]
options = { severity = "info" }   # `info` includes the unquoted variables (`rm -r $dir`)

# Copied code: shared instead, in one module or one component.
[rules.duplicate-function]
kind = "duplicate"
files = ["**/*.luau"]
options = { pattern = '^local function ([A-Za-z_][A-Za-z0-9_]*)', comment = "--", message = "local function defined in several files: share it" }

[rules.duplicate-component]
kind = "duplicate"
files = ["**/*.plm"]
options = { pattern = '^\s*component ([A-Za-z_][A-Za-z0-9_]*)', comment = "//", message = "component defined in several files: share it" }

[rules.copied-instruction]
kind = "duplicate"
files = ["**/*.luau"]
options = { pattern = '^\s*(\S.{38,}\S)\s*$', minimum_files = 3, mask_strings = true, comment = "--", message = "instruction copied into several files: share it" }

# Quality, in report mode: a fault never fails a run; `pleamar-lint --plan` lists them.
# One rule per language: `comment` is the token that starts a comment there.
[rules.similar-code-luau]
kind = "similar-code"
report = true
files = ["**/*.luau"]
exclude = ["tests/**"]
options = { comment = "--", message = "block copied: share it" }

[rules.similar-code-plm]
kind = "similar-code"
report = true
files = ["**/*.plm"]
exclude = ["tests/**"]
options = { comment = "//", message = "block copied: share it" }

[rules.comment-language-luau]
kind = "comment-language"
report = true
files = ["**/*.luau"]
options = { comment = "--" }

[rules.comment-language-plm]
kind = "comment-language"
report = true
files = ["**/*.plm"]
options = { comment = "//" }

[rules.component-header]
kind = "header-comment"
report = true
files = ["**/*.plm"]
options = { declaration = '^\s*component ', comment = '^\s*// ', skip = '^\s*(let |$)', message = "component without a comment above it" }

[rules.function-header]
kind = "header-comment"
report = true
files = ["**/*.luau"]
options = { declaration = '^\s*(?:local\s+)?function\s', comment = '^\s*--', skip = '^\s*$', message = "function without a comment above it" }
```

- `luau-types` needs `pleamar`: in `PATH`, else `PLEAMAR=/path/to/pleamar`; in neither, ask the user where it is. Several scenes: one rule each,
  `[rules.types-bar]` with `kind = "luau-types"`.
- `shell-check`: leave out what is not `sh` or `bash` with `exclude` (Python, fish).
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
